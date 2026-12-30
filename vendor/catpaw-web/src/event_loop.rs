//! The event loop: tasks, timers, animation frames, and the driver that
//! runs them until the page is idle.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use catpaw_js::{Callback, SourceSite, Value};

use crate::net;
use crate::page::{Cx, PageState};
use crate::profile;
use crate::settle::{self, Initiator, PendingReport, SettlePolicy};

/// A unit of work run by the event loop with script quiescent.
pub struct Task {
    pub label: &'static str,
    interleave: bool,
    pub run: Box<dyn FnOnce(&mut Cx<'_>)>,
}

/// Runs the next queued task, if there is one, and performs a microtask
/// checkpoint after it.
pub fn run_one_task(cx: &mut Cx<'_>) -> bool {
    let task = cx.page.tasks.borrow_mut().pop_front();
    let Some(task) = task else {
        return false;
    };
    run_task(cx, task);
    true
}

fn run_task(cx: &mut Cx<'_>, task: Task) {
    let _span = profile::span("step", || format!("task {}", task.label));
    let page = cx.page;
    settle::with_initiator(page, Initiator::Task(task.label), || {
        (task.run)(cx);
        cx.checkpoint();
    });
}

/// Queues `f` to run as a task.
pub fn queue_task(page: &PageState, label: &'static str, f: impl FnOnce(&mut Cx<'_>) + 'static) {
    page.tasks.borrow_mut().push_back(Task {
        label,
        interleave: false,
        run: Box::new(f),
    });
}

/// Long sequences of independent requests can keep themselves alive. Yield
/// periodically to a due timer or rendering opportunity, including in CLI runs.
pub fn queue_request_task(
    page: &PageState,
    label: &'static str,
    f: impl FnOnce(&mut Cx<'_>) + 'static,
) {
    page.tasks.borrow_mut().push_back(Task {
        label,
        interleave: true,
        run: Box::new(f),
    });
}

#[derive(Clone)]
pub enum TimerAction {
    Call(Callback, Vec<Value>),
    /// A string handler, evaluated as a classic script.
    Eval(String),
    /// Work scheduled by the platform itself (request timeouts and such).
    Native(std::rc::Rc<dyn Fn(&mut Cx<'_>)>),
}

pub struct Timer {
    pub id: i32,
    pub action: TimerAction,
    /// `Some` for `setInterval`: the repeat interval in milliseconds.
    pub interval: Option<f64>,
    pub nesting: u32,
    /// The delay asked for, in milliseconds.
    pub delay_ms: f64,
    /// Where script set it (an index into the page's timer sites).
    pub site: Option<usize>,
}

/// Pending timers, ordered by deadline and then by creation.
#[derive(Default)]
pub struct Timers {
    next_id: i32,
    seq: u64,
    by_time: BTreeMap<(u64, u64), Timer>,
    index: HashMap<i32, (u64, u64)>,
}

/// Nonnegative finite f64 values sort in bit order. Preserve the exact
/// page deadline. Rounding to a microsecond could run a timer just before
/// a cache or cookie lifetime expired after a fractional network wait.
fn time_key(ms: f64) -> u64 {
    if ms > 0.0 { ms.to_bits() } else { 0 }
}

impl Timers {
    fn insert(&mut self, deadline_ms: f64, timer: Timer) {
        self.seq += 1;
        let key = (time_key(deadline_ms), self.seq);
        self.index.insert(timer.id, key);
        self.by_time.insert(key, timer);
    }

    fn remove(&mut self, id: i32) {
        if let Some(key) = self.index.remove(&id) {
            self.by_time.remove(&key);
        }
    }

    /// The earliest deadline, in milliseconds since the time origin.
    pub fn next_deadline(&self) -> Option<f64> {
        self.by_time.keys().next().map(|(t, _)| f64::from_bits(*t))
    }

    fn pop_due(&mut self, now_ms: f64) -> Option<(f64, Timer)> {
        let (&key, _) = self.by_time.iter().next()?;
        if key.0 > time_key(now_ms) {
            return None;
        }
        let timer = self.by_time.remove(&key)?;
        self.index.remove(&timer.id);
        Some((f64::from_bits(key.0), timer))
    }

    pub fn len(&self) -> usize {
        self.by_time.len()
    }

    /// The timers with their deadlines (milliseconds since the time
    /// origin), soonest first.
    pub fn iter(&self) -> impl Iterator<Item = (f64, &Timer)> {
        self.by_time
            .iter()
            .map(|((t, _), timer)| (f64::from_bits(*t), timer))
    }

    pub fn is_empty(&self) -> bool {
        self.by_time.is_empty()
    }
}

/// Timers nested deeper than this are clamped to [`NESTED_TIMER_MIN_MS`].
const TIMER_NESTING_CLAMP: u32 = 5;
const NESTED_TIMER_MIN_MS: f64 = 4.0;

fn clamp_delay(delay: f64, nesting: u32) -> f64 {
    if nesting > TIMER_NESTING_CLAMP && delay < NESTED_TIMER_MIN_MS {
        NESTED_TIMER_MIN_MS
    } else {
        delay
    }
}

/// `setTimeout` / `setInterval`, for the platform's own timers.
pub fn set_timer(page: &PageState, action: TimerAction, delay_ms: i32, repeat: bool) -> i32 {
    set_timer_at(page, action, delay_ms, repeat, None)
}

/// `setTimeout` / `setInterval` from script at `site`.
pub fn set_timer_at(
    page: &PageState,
    action: TimerAction,
    delay_ms: i32,
    repeat: bool,
    site: Option<SourceSite>,
) -> i32 {
    let nesting = page.timer_nesting.get() + 1;
    let asked = f64::from(delay_ms.max(0));
    let delay = clamp_delay(asked, nesting);
    let site = site.map(|site| settle::arm_site(page, site, asked, repeat));
    let mut timers = page.timers.borrow_mut();
    timers.next_id += 1;
    let id = timers.next_id;
    let deadline = page.clock.peek() + delay;
    timers.insert(
        deadline,
        Timer {
            id,
            action,
            interval: repeat.then_some(asked),
            nesting,
            delay_ms: asked,
            site,
        },
    );
    id
}

/// `clearTimeout` / `clearInterval` (they share one id space).
pub fn clear_timer(page: &PageState, id: i32) {
    page.timers.borrow_mut().remove(id);
}

fn run_timer(cx: &mut Cx<'_>, fired_at: f64, timer: Timer) {
    let _span = profile::span("step", || match timer.site {
        Some(i) => match cx.page.settle.sites.borrow().get(i) {
            Some(site) => format!("timer {}", site.site),
            None => "timer".to_string(),
        },
        None => "timer (no site)".to_string(),
    });
    // Re-arm an interval before running it, so the callback can clear it.
    if let Some(interval) = timer.interval {
        let nesting = timer.nesting + 1;
        let next = fired_at + clamp_delay(interval, nesting).max(0.001);
        if let Some(site) = timer.site {
            settle::rearm_site(cx.page, site);
        }
        cx.page.timers.borrow_mut().insert(
            next,
            Timer {
                id: timer.id,
                action: timer.action.clone(),
                interval: timer.interval,
                nesting,
                delay_ms: timer.delay_ms,
                site: timer.site,
            },
        );
    }
    let page = cx.page;
    settle::with_initiator(page, Initiator::Timer { site: timer.site }, || {
        fire_timer(cx, timer);
    });
}

fn fire_timer(cx: &mut Cx<'_>, timer: Timer) {
    cx.page.timer_nesting.set(timer.nesting);
    let result = match &timer.action {
        TimerAction::Call(callback, args) => {
            cx.script.call(callback, &Value::Window, args).map(drop)
        }
        TimerAction::Eval(source) => {
            let url = cx.page.url.borrow().to_string();
            cx.script.eval_script(source, &url, 1).map(drop)
        }
        TimerAction::Native(run) => {
            run(cx);
            Ok(())
        }
    };
    cx.page.timer_nesting.set(0);
    if let Err(e) = result {
        cx.report_exception(&e);
    }
    cx.checkpoint();
}

/// The length of an animation frame, in milliseconds.
const FRAME_MS: f64 = 1000.0 / 60.0;

#[derive(Default)]
pub struct RafState {
    next_id: u32,
    callbacks: Vec<(u32, Callback)>,
    // Installed only while a realm has scroll-linked effects. Never keep
    // an outstanding timer solely because a timeline is attached.
    timeline_sampler: Option<Callback>,
    /// When the next frame runs, if anything is waiting for it.
    deadline: Option<f64>,
    /// Callbacks of the frame being run that were cancelled before their turn.
    cancelled: Vec<u32>,
}

/// Makes sure a frame is coming: animation frame callbacks, then the
/// observers that look at the rendered document.
impl RafState {
    pub(crate) fn next_deadline(&self) -> Option<f64> {
        self.deadline
    }
    /// Whether a frame is coming.
    pub fn is_requested(&self) -> bool {
        self.deadline.is_some()
    }
}

pub(crate) fn request_frame(page: &PageState) {
    let mut raf = page.raf.borrow_mut();
    if raf.deadline.is_none() {
        let now = page.clock.peek();
        raf.deadline = Some(((now / FRAME_MS).floor() + 1.0) * FRAME_MS);
    }
}

/// Register the binding's private frame sampler. It uses weak references
/// to animations and releases this callback when the last one goes away.
pub fn set_timeline_sampler(page: &PageState, callback: Option<Callback>) {
    let active = callback.is_some();
    page.raf.borrow_mut().timeline_sampler = callback;
    if active {
        request_frame(page);
    }
}

pub(crate) fn scroll_timeline_changed(page: &PageState) {
    if page.raf.borrow().timeline_sampler.is_some() {
        request_frame(page);
    }
}

pub fn request_animation_frame(page: &PageState, callback: Callback) -> u32 {
    let id = {
        let mut raf = page.raf.borrow_mut();
        raf.next_id += 1;
        let id = raf.next_id;
        raf.callbacks.push((id, callback));
        id
    };
    request_frame(page);
    id
}

pub fn cancel_animation_frame(page: &PageState, id: u32) {
    let mut raf = page.raf.borrow_mut();
    raf.callbacks.retain(|(i, _)| *i != id);
    raf.cancelled.push(id);
}

fn run_frame(cx: &mut Cx<'_>) {
    let _span = profile::span("step", || "frame".to_string());
    let page = cx.page;
    let before = settle::content_changes(page);
    settle::with_initiator(page, Initiator::Frame, || run_frame_callbacks(cx));
    // Frames that change no content (a canvas animation, a spinner) stop
    // holding the page up after a few.
    let quiet = &page.settle.quiet_frames;
    if settle::content_changes(page) == before {
        quiet.set(quiet.get().saturating_add(1));
    } else {
        quiet.set(0);
    }
}

fn run_frame_callbacks(cx: &mut Cx<'_>) {
    let callbacks = {
        let mut raf = cx.page.raf.borrow_mut();
        raf.deadline = None;
        raf.cancelled.clear();
        std::mem::take(&mut raf.callbacks)
    };
    crate::autofocus::flush(cx);
    crate::layout::advance_scrolls(cx);
    // End the borrow before invoking code that might schedule another
    // frame or cancel the last effect during a style or geometry read.
    let sampler = cx.page.raf.borrow().timeline_sampler.clone();
    if let Some(sampler) = sampler
        && let Err(error) = cx.script.call(&sampler, &Value::Window, &[])
    {
        cx.report_exception(&error);
    }
    let scripted = !callbacks.is_empty();
    let timestamp = Value::Number(cx.page.clock.peek());
    for (id, callback) in callbacks {
        // An earlier callback of this frame may have cancelled this one.
        if cx.page.raf.borrow().cancelled.contains(&id) {
            continue;
        }
        if let Err(e) = cx
            .script
            .call(&callback, &Value::Window, std::slice::from_ref(&timestamp))
        {
            cx.report_exception(&e);
        }
    }
    cx.checkpoint();
    crate::layout::flush_scrolls(cx.page);
    crate::intersection_observer::update(cx);
    if scripted {
        crate::layout::record_position_options(cx.page);
    }
    crate::resize_observer::update(cx);
    crate::layout::render_containment(cx, scripted);
}

/// Keep the current parser insertion point while waiting. Network time
/// bounds virtual time, so a fast response cannot be overtaken by a timer
/// arbitrarily far in the future.
pub(crate) fn parser_fetch(
    cx: &mut Cx<'_>,
    script: catpaw_dom::NodeId,
    request: net::NetRequest,
) -> net::NetResult {
    let page = cx.page;
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let ready = slot.clone();
    let token = net::start_request(page, request, move |_, response| {
        *ready.borrow_mut() = Some(response)
    });
    let start = Instant::now();
    let wall = page.config.script_budget.unwrap_or(Duration::from_secs(30));
    let initial = page.clock.peek();
    let mut steps = 0;
    loop {
        let left = wall.saturating_sub(start.elapsed());
        if left.is_zero() || page.navigation.borrow().is_some() {
            if let Some(token) = token {
                net::abort_request(page, token);
            }
            return Err("parser script fetch interrupted".into());
        }
        net::deliver(cx, Some(Duration::from_millis(8).min(left)));
        if let Some(result) = slot.borrow_mut().take() {
            return result;
        }
        if page.clock.is_virtual() {
            page.clock
                .advance_to(initial + start.elapsed().as_secs_f64() * 1000.);
        }
        if steps >= 1024 {
            continue;
        }
        let now = page.clock.peek();
        let due = page.timers.borrow_mut().pop_due(now);
        if let Some((at, timer)) = due {
            run_timer(cx, at, timer);
            steps += 1;
        }
        if page
            .raf
            .borrow()
            .deadline
            .is_some_and(|deadline| deadline <= now)
            && !crate::view_transitions::holding(page)
            && !crate::scripting::rendering_blocked(page, script)
        {
            run_frame(cx);
            steps += 1;
        }
    }
}

/// Bounds on one run of the event loop.
#[derive(Clone, Debug)]
pub struct LoopLimits {
    /// Real time the run may take.
    pub wall: Duration,
    /// Virtual time the run may skip ahead, in milliseconds.
    pub virtual_ms: f64,
    /// Number of tasks, timers and frames the run may execute.
    pub max_steps: u64,
    /// With a policy the run stops as soon as only work the policy ignores
    /// is left ([`StopReason::Settled`]); without one, only when nothing at
    /// all is.
    pub settle: Option<SettlePolicy>,
}

impl Default for LoopLimits {
    fn default() -> Self {
        Self {
            wall: Duration::from_secs(15),
            virtual_ms: 10_000.0,
            max_steps: 200_000,
            settle: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// Nothing left to do: no tasks, timers, frames or requests.
    Idle,
    /// Only work the settle policy ignores is left (polling, far timers,
    /// analytics requests).
    Settled,
    WallBudget,
    VirtualBudget,
    StepBudget,
    /// Script asked to navigate away.
    Navigation,
    /// The page asked the embedder for something (a frame to open, a
    /// worker to start) that is done between runs; the loop goes on once
    /// it is.
    Commands,
    /// A network poll yielded to another frame with a parser or pending load.
    FrameWait,
}

#[derive(Clone, Debug)]
pub struct LoopReport {
    pub stop: StopReason,
    pub steps: u64,
    pub virtual_advanced_ms: f64,
    pub pending_timers: usize,
    pub inflight_requests: usize,
    /// What was still going on, when the run had a settle policy.
    pub pending: Option<PendingReport>,
}

impl StopReason {
    /// Whether the page was done: idle, or settled by the policy.
    pub fn is_settled(self) -> bool {
        matches!(self, StopReason::Idle | StopReason::Settled)
    }
}

/// How long the loop listens to open WebSockets with nothing else to do
/// before the page counts as idle.
const SOCKET_GRACE: Duration = Duration::from_secs(1);

/// Runs the event loop until the page is idle (or, with a settle policy,
/// settled) or a limit is reached.
pub fn run(cx: &mut Cx<'_>, limits: &LoopLimits) -> LoopReport {
    let started = Instant::now();
    let mut steps = 0u64;
    let mut advanced = 0.0f64;
    // Real time spent listening to sockets since the last step.
    let mut socket_silence = Duration::ZERO;
    let mut steps_at_silence = 0u64;
    let policy = limits.settle.as_ref();
    if policy.is_some() {
        settle::reset_targets(cx.page);
    }
    // Whatever ran before the loop (a script evaluated by the embedder,
    // say) may have queued microtasks; they run before the loop can be
    // found idle.
    cx.checkpoint();

    let stop = loop {
        if cx.page.workers.is_closed() {
            break StopReason::Idle;
        }
        if cx.page.navigation.borrow().is_some() {
            break StopReason::Navigation;
        }
        if started.elapsed() >= limits.wall {
            break StopReason::WallBudget;
        }
        if steps >= limits.max_steps {
            break StopReason::StepBudget;
        }

        // A timeout may become runnable even when the queue never empties.
        if crate::idle::run(cx, false) {
            steps += 1;
            continue;
        }

        if net::deliver(cx, None) > 0 {
            steps += 1;
            continue;
        }

        if crate::scripting::resume_parser(cx) {
            steps += 1;
            continue;
        }

        // A channel can continuously repost itself. Let due timers and
        // rendering work run even while the task queue stays nonempty.
        let yield_to_clock = steps.is_multiple_of(16)
            && (cx.page.config.controller_poll
                || cx.page.tasks.borrow().front().is_some_and(|t| t.interleave))
            && {
                let now = cx.page.clock.peek();
                cx.page
                    .timers
                    .borrow()
                    .next_deadline()
                    .is_some_and(|t| t <= now)
                    || (cx.page.raf.borrow().deadline.is_some_and(|t| t <= now)
                        && !crate::view_transitions::holding(cx.page))
            };
        let task = if yield_to_clock {
            None
        } else {
            cx.page.tasks.borrow_mut().pop_front()
        };
        if let Some(task) = task {
            run_task(cx, task);
            steps += 1;
            continue;
        }

        // An HTTP refresh or dynamically inserted refresh element can
        // schedule a zero-delay timer. Publish the completed child and
        // queue its parent's load notification before starting that timer.
        if cx.page.frames.needs_document_pump() {
            break StopReason::Commands;
        }

        let now = cx.page.clock.peek();
        let due_at = cx
            .page
            .timers
            .borrow()
            .next_deadline()
            .filter(|t| *t <= now);
        if let Some(due_at) = due_at
            && cx.page.clock.is_virtual()
            && let Some(wait) = net::real_time_before(cx.page, due_at, policy)
        {
            // The clock ran ahead of real time while a response was on
            // its way: give the response the time it would have had.
            let wait = wait.min(limits.wall.saturating_sub(started.elapsed()));
            if net::deliver(cx, Some(wait)) > 0 {
                steps += 1;
                continue;
            }
        }
        let due = cx.page.timers.borrow_mut().pop_due(now);
        if let Some((fired_at, timer)) = due {
            run_timer(cx, fired_at, timer);
            steps += 1;
            continue;
        }

        if crate::css_events::update(cx) {
            steps += 1;
            continue;
        }
        crate::frames::resume_lazy(cx.page);
        crate::canvas::resume_lazy(cx.page);
        crate::media_elements::resume_lazy(cx);
        crate::intersection_observer::request_frame_if_stale(cx.page);
        crate::resize_observer::request_frame_if_stale(cx.page);
        crate::layout::request_visibility_frame(cx.page);
        let frame = if crate::view_transitions::holding(cx.page) {
            None
        } else {
            cx.page.raf.borrow().deadline
        };
        if frame.is_some_and(|t| t <= now) {
            run_frame(cx);
            steps += 1;
            continue;
        }

        // Nothing is runnable right now. What the page asked of the
        // embedder goes before any wait: a frame to open may be what the
        // page waits for next, and its document is on its way only once
        // the frame is opened.
        if cx.page.frames.has_commands() || cx.page.workers.has_commands() {
            break StopReason::Commands;
        }
        if crate::idle::run(cx, true) {
            steps += 1;
            continue;
        }
        // Wait for whatever comes next. A policy leaves out what it does
        // not wait for.
        let (next_timer, frame) = match policy {
            Some(policy) => (
                settle::next_blocking_timer(cx.page, policy, now),
                frame.filter(|_| settle::frames_active(cx.page, policy)),
            ),
            None => (cx.page.timers.borrow().next_deadline(), frame),
        };
        let mut next = match (next_timer, frame) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if let Some(wake) = crate::idle::wakeup(cx.page) {
            next = Some(next.map_or(wake, |t| t.min(wake)));
        }
        let remaining = limits.wall.saturating_sub(started.elapsed());

        let parser_waiting = cx.page.scripts.parser_waiting();
        let inflight = match policy {
            _ if parser_waiting => net::inflight(cx.page),
            Some(policy) => settle::blocking_requests(cx.page, policy),
            None => net::inflight(cx.page),
        };
        if inflight > 0 {
            // The network runs in real time. While waiting for it, a virtual
            // clock follows real time instead of jumping ahead: timers then
            // neither overtake a response that is about to arrive nor stall
            // behind one that never does.
            // A leaf frame can be waiting for a resource that its parent
            // requests, releases or cancels after a message from this realm.
            // Keep giving the parent turns after the child parser finishes.
            let share_turn = parser_waiting
                || cx.page.frames.child_count() != 0
                || cx.page.frames.parent().is_some();
            let mut wait = Duration::from_millis(if share_turn { 8 } else { 50 }).min(remaining);
            if let Some(t) = next {
                wait = wait.min(Duration::from_secs_f64(((t - now) / 1000.0).max(0.0)));
            }
            let waiting_since = Instant::now();
            if net::deliver(cx, Some(wait)) == 0 {
                if cx.page.clock.is_virtual() {
                    let waited = waiting_since.elapsed().as_secs_f64() * 1000.0;
                    cx.page.clock.advance_to(now + waited.max(0.001));
                }
                // Return control to the frame scheduler instead of
                // monopolizing it for the duration of a child's download.
                if share_turn {
                    cx.page.scripts.parser_waited.set(waiting_since.elapsed());
                    break StopReason::FrameWait;
                }
            }
            continue;
        }

        // An open WebSocket may speak at any time, but nothing says when:
        // the loop listens a while after the last step, then counts the
        // page as idle.
        if steps != steps_at_silence {
            steps_at_silence = steps;
            socket_silence = Duration::ZERO;
        }
        if !cx.page.config.controller_poll
            && net::open_sockets(cx.page) > 0
            && socket_silence < SOCKET_GRACE
        {
            let mut wait = Duration::from_millis(50).min(remaining);
            if let Some(t) = next {
                wait = wait.min(Duration::from_secs_f64(((t - now) / 1000.0).max(0.0)));
            }
            let waiting_since = Instant::now();
            let delivered = net::deliver(cx, Some(wait));
            let waited = waiting_since.elapsed();
            if delivered > 0 {
                steps += 1;
            } else {
                socket_silence += waited;
                if cx.page.clock.is_virtual() {
                    cx.page
                        .clock
                        .advance_to(now + (waited.as_secs_f64() * 1000.0).max(0.001));
                }
            }
            continue;
        }

        // A document still being changed may be changed again: it has to
        // go quiet for a moment first.
        if let Some(policy) = policy
            && let Some(quiet) = settle::quiet_at(cx.page, policy, now)
        {
            next = Some(next.map_or(quiet, |n| n.min(quiet)));
        }

        let Some(next) = next else {
            break match policy {
                Some(_) if !nothing_left(cx.page) => StopReason::Settled,
                _ => StopReason::Idle,
            };
        };
        if cx.page.clock.is_virtual() {
            let jump = (next - now).max(0.0);
            if advanced + jump > limits.virtual_ms {
                // The page's time still moves on by what the budget has
                // left, so that runs in slices reach a distant timer.
                let rest = limits.virtual_ms - advanced;
                if rest > 0.0 {
                    advanced += rest;
                    cx.page.clock.advance_to(now + rest);
                }
                break StopReason::VirtualBudget;
            }
            advanced += jump;
            cx.page.clock.advance_to(next);
        } else {
            let wait = Duration::from_secs_f64(((next - now) / 1000.0).max(0.0));
            if wait >= remaining {
                std::thread::sleep(remaining);
                break StopReason::WallBudget;
            }
            std::thread::sleep(wait);
        }
    };

    LoopReport {
        stop,
        steps,
        virtual_advanced_ms: advanced,
        pending_timers: cx.page.timers.borrow().len(),
        inflight_requests: net::inflight(cx.page),
        pending: policy.map(|policy| settle::report(cx.page, policy)),
    }
}

/// Work that should wake an attached interactive controller.
pub fn controller_pending(page: &PageState) -> bool {
    page.config.controller_poll
        && (page.frames.has_commands() || !page.tasks.borrow().is_empty() || !nothing_left(page))
}

/// Whether the page has nothing at all left to do.
fn nothing_left(page: &PageState) -> bool {
    page.timers.borrow().is_empty()
        && !page.raf.borrow().is_requested()
        && net::inflight(page) == 0
        && net::open_sockets(page) == 0
}
