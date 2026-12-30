//! The `History` interface over the document's session history.
//!
//! Each traversable has a shared list of steps. Script values stay
//! with the live document. Frame history stores URLs and local offsets.

use crate::frames::FrameId;
use crate::page::PageState;
use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId, Value};
use url::Url;

use crate::event_loop::queue_task;
use crate::events::{self, EventData};
use crate::generated::{self as web, InterfaceId, ScrollRestoration};
use crate::page::{Cx, NavigationRequest};
use crate::{Web, platform_object};

#[derive(Clone, Debug)]
struct Step {
    frame: FrameId,
    before: Url,
    after: Url,
    /// Same-document entries can be revisited without a network load
    /// only as long as the owning realm is current.
    local: Option<(u64, usize)>,
}

#[derive(Default, Debug)]
pub(crate) struct JointHistory {
    steps: Vec<Step>,
    cursor: usize,
}

impl JointHistory {
    pub(crate) fn forget(&mut self, frame: FrameId) {
        self.cursor -= self.steps[..self.cursor]
            .iter()
            .filter(|s| s.frame == frame)
            .count();
        self.steps.retain(|s| s.frame != frame);
    }
    fn add(&mut self, step: Step, replace: bool) {
        if replace {
            if let Some(old) = self.steps[..self.cursor]
                .iter_mut()
                .rev()
                .find(|s| s.frame == step.frame)
            {
                old.after = step.after.clone();
                if step.local.is_none() {
                    old.local = None;
                }
            }
            if let Some(next) = self.steps[self.cursor..]
                .iter_mut()
                .find(|s| s.frame == step.frame)
            {
                next.before = step.after;
            }
            return;
        }
        self.steps.truncate(self.cursor);
        self.steps.push(step);
        self.cursor += 1;
    }
}

fn record(page: &PageState, next: &Url, replace: bool, local: Option<usize>) {
    let Some(frame) = page.frames.id() else {
        return;
    };
    let tree = page.frames.tree();
    let mut tree = tree.borrow_mut();
    if !tree.contains(frame) {
        return;
    }
    let top = tree.top_of(frame);
    let before = page.url.borrow().clone();
    let step = Step {
        frame,
        before,
        after: next.clone(),
        local: local.map(|index| (page.epoch, index)),
    };
    tree.histories.entry(top).or_default().add(step, replace);
}

pub fn record_navigation(page: &PageState, next: &Url, replace: bool) {
    let blank = page.url.borrow().as_str() == "about:blank";
    record(page, next, replace || blank, None);
}

fn joint_length(page: &PageState) -> u32 {
    let Some(top) = page.frames.top() else {
        return page.history.borrow().entries.len() as u32;
    };
    let tree = page.frames.tree();
    let tree = tree.borrow();
    let offsets = tree
        .active_document(top)
        .map_or(0, |p| p.config.history_before + p.config.history_after);
    let count = tree.histories.get(&top).map_or(0, |h| h.steps.len());
    (count as u32).saturating_add(1).saturating_add(offsets)
}

pub struct HistoryObject;
platform_object!(HistoryObject, History);

pub struct HistoryEntry {
    pub url: Url,
    /// The entry's state, already structured-cloned.
    pub state: Value,
    scroll: Option<(f32, f32)>,
    restoration: ScrollRestoration,
}

pub struct HistoryState {
    pub entries: Vec<HistoryEntry>,
    pub index: usize,
    pub scroll_restoration: ScrollRestoration,
}

impl HistoryState {
    pub fn new(url: Url) -> Self {
        Self {
            entries: vec![HistoryEntry {
                url,
                state: Value::Null,
                scroll: None,
                restoration: ScrollRestoration::Auto,
            }],
            index: 0,
            scroll_restoration: ScrollRestoration::Auto,
        }
    }
}

fn set_document_url(cx: &Cx<'_>, url: &Url) {
    *cx.page.url.borrow_mut() = url.clone();
    cx.dom_mut().document_data_mut().url = Some(url.clone());
}

/// Notify the active document before a same- or cross-document history
/// change. No DOM, history, or frame tree borrow survives the callback.
/// A listener can cancel the change or take over the commit.
pub(crate) fn begin_navigation(
    cx: &mut Cx<'_>,
    url: &Url,
    kind: &str,
    source: &str,
    index: Option<usize>,
    element: Option<catpaw_dom::NodeId>,
    download: Option<&str>,
) -> bool {
    if !cx.script.has_navigation_api() {
        return false;
    }
    let args = [
        Value::String(url.to_string()),
        Value::String(kind.into()),
        Value::String(source.into()),
        Value::Number(index.map_or(-1.0, |n| n as f64)),
        element.map_or(Value::Null, Value::Node),
        download.map_or(Value::Null, |v| Value::String(v.into())),
    ];
    matches!(
        cx.script.navigation_lifecycle("historyBefore", &args),
        Ok(Value::Bool(true))
    )
}

pub(crate) fn did_navigate(cx: &mut Cx<'_>, kind: &str) {
    if !cx.script.has_navigation_api() {
        return;
    }
    let (index, url) = {
        let history = cx.page.history.borrow();
        (
            history.index,
            history.entries[history.index].url.to_string(),
        )
    };
    let _ = cx.script.navigation_lifecycle(
        "historyAfter",
        &[
            Value::String(kind.into()),
            Value::Number(index as f64),
            Value::String(url),
        ],
    );
}

/// The Navigation API follows the history URL checks. Only the navigation
/// driver reports this commit, avoiding recursive navigate events.
pub fn commit_navigation(cx: &mut Cx<'_>, url: String, replace: bool) -> Fallible<()> {
    push_or_replace(cx, Value::Null, Some(url), replace, false)
}

pub fn scroll_to_fragment(cx: &mut Cx<'_>) {
    cx.page.scripts.fragment_handled.set(true);
    crate::fragment::navigate(cx, true);
}

pub fn queue_fragment_event(cx: &mut Cx<'_>, old: Url) {
    let new_url = cx.page.url.borrow().clone();
    if old.fragment() != new_url.fragment() && without_fragment(&old) == without_fragment(&new_url)
    {
        queue_task(cx.page, "hashchange", move |cx| {
            fire_hashchange(cx, &old, &new_url)
        });
    }
}

/// Adds (or, with `replace`, overwrites) the current entry and makes `url`
/// the document URL.
pub(crate) fn commit_entry(cx: &Cx<'_>, url: Url, state: Value, replace: bool) {
    let index = cx.page.history.borrow().index;
    record(cx.page, &url, replace, Some(index));
    set_document_url(cx, &url);
    let mut history = cx.page.history.borrow_mut();
    let index = history.index;
    let entry = HistoryEntry {
        url,
        state,
        scroll: None,
        restoration: history.scroll_restoration,
    };
    if replace {
        history.entries[index] = entry;
    } else {
        history.entries[index].scroll = Some(crate::layout::window_scroll(cx.page));
        history.entries[index].restoration = history.scroll_restoration;
        history.entries.truncate(index + 1);
        history.entries.push(entry);
        history.index = index + 1;
    }
}

/// Preserve a viewport position when the embedder reloads this document.
pub fn reload_scroll(page: &PageState) -> Option<(f32, f32)> {
    (page.history.borrow().scroll_restoration == ScrollRestoration::Auto)
        .then(|| crate::layout::window_scroll(page))
}

pub fn restore_reload_scroll(cx: &mut Cx<'_>, position: (f32, f32)) {
    crate::layout::restore_viewport(cx, position);
}

fn without_fragment(url: &Url) -> Url {
    let mut url = url.clone();
    url.set_fragment(None);
    url
}

/// Dispatch synchronously after applying the new entry. Keep all
/// history borrows out of listener execution, including reentrant pushes.
pub(crate) fn fire_popstate(cx: &mut Cx<'_>, state: Value) {
    let mut event = events::Event::new("popstate", false, false, cx.page.clock.peek());
    event.iface = InterfaceId::PopStateEvent;
    event.trusted = true;
    event.data = EventData::PopState {
        state,
        has_ua_visual_transition: false,
    };
    let event = cx.page.alloc(event);
    events::dispatch(cx, EventTargetRef::Window, event);
}

/// Fires `hashchange` at the window.
pub(crate) fn fire_hashchange(cx: &mut Cx<'_>, old_url: &Url, new_url: &Url) {
    let mut event = events::Event::new("hashchange", false, false, cx.page.clock.peek());
    event.iface = InterfaceId::HashChangeEvent;
    event.trusted = true;
    event.data = EventData::HashChange {
        old_url: old_url.to_string(),
        new_url: new_url.to_string(),
    };
    let event = cx.page.alloc(event);
    events::dispatch(cx, EventTargetRef::Window, event);
}

/// Moves `delta` entries through the session history.
/// `history.go(delta)`, carried out now: within the document when the
/// entry is one of its own, else as a navigation request for the
/// embedder.
pub fn traverse(cx: &mut Cx<'_>, delta: i32) {
    if delta == 0 {
        return;
    }
    let Some(top) = cx.page.frames.top() else {
        return traverse_local(cx, delta);
    };
    let tree = cx.page.frames.tree();
    let path = {
        let mut tree = tree.borrow_mut();
        let state = tree.histories.entry(top).or_default();
        let end = state.cursor as i64 + i64::from(delta);
        if end < 0 || end > state.steps.len() as i64 {
            None
        } else {
            let end = end as usize;
            let mut path = state.steps[state.cursor.min(end)..state.cursor.max(end)].to_vec();
            if delta < 0 {
                path.reverse();
            }
            // Check the entire affected set before changing the joint
            // cursor. A rejected traversal cannot move another frame or
            // consume a step which the top-level document might use.
            if cx.page.config.sandbox_domain
                && let Some(me) = cx.page.frames.id()
                && path.iter().any(|step| !tree.may_target(me, step.frame))
            {
                return;
            }
            Some((path, end))
        }
    };
    let Some((path, end)) = path else {
        return traverse_local(cx, delta);
    };
    // Dispatch before changing the joint cursor. If the active document
    // cancels, a later traversal must still begin at the original entry.
    if let Some(frame) = cx.page.frames.id()
        && let Some(step) = path.iter().rev().find(|step| step.frame == frame)
        && let Some((epoch, index)) = step.local
        && epoch == cx.page.epoch
    {
        let target = if delta < 0 { index } else { index + 1 };
        let movement = target as i64 - cx.page.history.borrow().index as i64;
        if let Ok(movement) = i32::try_from(movement)
            && cancel_traversal(cx, movement)
        {
            return;
        }
    }
    {
        let mut tree = tree.borrow_mut();
        let state = tree.histories.entry(top).or_default();
        if state.cursor as i64 + i64::from(delta) != end as i64 || end > state.steps.len() {
            return;
        }
        state.cursor = end;
    }
    // Collapse consecutive changes for the same target into one commit.
    let mut visited = std::collections::HashSet::new();
    for step in path.into_iter().rev() {
        if !visited.insert(step.frame) {
            continue;
        }
        let Some(page) = tree.borrow().active_document(step.frame) else {
            continue;
        };
        let backward = delta < 0;
        if let Some((epoch, index)) = step.local
            && page.epoch == epoch
        {
            let target = if backward { index } else { index + 1 };
            let movement = target as i64 - page.history.borrow().index as i64;
            if let Ok(movement) = i32::try_from(movement) {
                if cx.page.frames.id() == Some(step.frame) {
                    apply_traversal(cx, movement);
                } else {
                    queue_task(&page, "frame history traversal", move |cx| {
                        traverse_local(cx, movement)
                    });
                }
            }
        } else {
            let url = if backward { step.before } else { step.after };
            *page.navigation.borrow_mut() = Some(NavigationRequest {
                traverse: if backward { -1 } else { 1 },
                ..NavigationRequest::get(url, true)
            });
        }
    }
}

/// Convert a destination in the active document's entry list to a
/// joint-history delta, accounting for intervening iframe navigations.
pub fn traverse_entry(cx: &mut Cx<'_>, delta: i32) {
    if delta == 0 {
        return;
    }
    let joint = (|| {
        let frame = cx.page.frames.id()?;
        let top = cx.page.frames.top()?;
        let target = cx
            .page
            .history
            .borrow()
            .index
            .checked_add_signed(delta as isize)?;
        let tree = cx.page.frames.tree();
        let tree = tree.borrow();
        let state = tree.histories.get(&top)?;
        let key = if delta < 0 {
            target
        } else {
            target.checked_sub(1)?
        };
        let index = state
            .steps
            .iter()
            .position(|step| step.frame == frame && step.local == Some((cx.page.epoch, key)))?;
        let cursor = if delta < 0 { index } else { index + 1 };
        i32::try_from(cursor as i64 - state.cursor as i64).ok()
    })();
    traverse(cx, joint.unwrap_or(delta));
}

fn cancel_traversal(cx: &mut Cx<'_>, delta: i32) -> bool {
    if delta == 0 || !cx.script.has_navigation_api() {
        return false;
    }
    let entry = {
        let history = cx.page.history.borrow();
        history
            .index
            .checked_add_signed(delta as isize)
            .and_then(|i| history.entries.get(i).map(|e| (i, e.url.clone())))
    };
    entry.is_some_and(|(target, url)| {
        begin_navigation(cx, &url, "traverse", "traverse", Some(target), None, None)
    })
}

fn traverse_local(cx: &mut Cx<'_>, delta: i32) {
    if !cancel_traversal(cx, delta) {
        apply_traversal(cx, delta)
    }
}

fn apply_traversal(cx: &mut Cx<'_>, delta: i32) {
    let (old_url, new_url, state, restore, scroll) = {
        let mut history = cx.page.history.borrow_mut();
        let target = history.index as i64 + i64::from(delta);
        if target < 0 || target >= history.entries.len() as i64 {
            // Beyond this document's entries: the embedder loads another
            // document, if the session has one that way.
            let config = &cx.page.config;
            let session_index = i64::from(config.history_before) + history.index as i64;
            let session_len = i64::from(config.history_before)
                + history.entries.len() as i64
                + i64::from(config.history_after);
            let session_target = session_index + i64::from(delta);
            if session_target >= 0 && session_target < session_len {
                let url = cx.page.url.borrow().clone();
                *cx.page.navigation.borrow_mut() = Some(NavigationRequest {
                    traverse: delta,
                    ..NavigationRequest::get(url, false)
                });
            }
            return;
        }
        let target = target as usize;
        if target == history.index {
            return;
        }
        let index = history.index;
        let old_url = history.entries[index].url.clone();
        history.entries[index].scroll = Some(crate::layout::window_scroll(cx.page));
        history.entries[index].restoration = history.scroll_restoration;
        history.index = target;
        history.scroll_restoration = history.entries[target].restoration;
        let entry = &history.entries[target];
        (
            old_url,
            entry.url.clone(),
            entry.state.clone(),
            entry.restoration == ScrollRestoration::Auto,
            entry.scroll,
        )
    };
    // A valid local history traversal supersedes the outstanding
    // navigation of this document. Cancel only this frame's pending
    // navigation, after destination and sandbox checks have succeeded.
    // Do this before popstate can schedule a new destination.
    cx.page.navigation.borrow_mut().take();
    cx.page.frames.stop_navigation();
    set_document_url(cx, &new_url);
    did_navigate(cx, "traverse");
    if *cx.page.url.borrow() != new_url {
        return;
    }
    crate::fragment::navigate(cx, restore && scroll.is_none());

    fire_popstate(cx, state);

    if restore
        && let Some(position) = scroll
        && *cx.page.url.borrow() == new_url
    {
        crate::layout::restore_viewport(cx, position);
    }

    if old_url.fragment() != new_url.fragment()
        && without_fragment(&old_url) == without_fragment(&new_url)
    {
        fire_hashchange(cx, &old_url, &new_url);
    }
}

/// <https://html.spec.whatwg.org/multipage/#shared-history-push/replace-state-steps>
fn push_or_replace(
    cx: &mut Cx<'_>,
    data: Value,
    url: Option<String>,
    replace: bool,
    notify: bool,
) -> Fallible<()> {
    let state = cx.script.clone_for_storage(&data)?;
    let current = cx.page.url.borrow().clone();
    // An absent, null or empty URL keeps the complete active URL,
    // including its fragment. Only a nonempty value uses the base URL.
    let new_url = match url.filter(|input| !input.is_empty()) {
        None => current.clone(),
        Some(input) => {
            let parsed = cx.page.resolve_document_url(&input).ok_or_else(|| {
                Exception::security(format!("'{input}' cannot be parsed as a URL"))
            })?;
            // Calling origin() twice for an opaque URL returns distinct
            // tokens. Reusing the exact document URL (or only changing
            // its fragment) still creates a same-document history entry.
            if (without_fragment(&parsed) != without_fragment(&current)
                && parsed.origin() != current.origin())
                || parsed.username() != current.username()
                || parsed.password() != current.password()
            {
                return Err(Exception::security(format!(
                    "A history state object with URL '{parsed}' cannot be created in a document with origin '{}'",
                    current.origin().ascii_serialization()
                )));
            }
            parsed
        }
    };
    let kind = if replace { "replace" } else { "push" };
    if notify && begin_navigation(cx, &new_url, kind, "history", None, None, None) {
        return Ok(());
    }
    commit_entry(cx, new_url, state, replace);
    if notify {
        did_navigate(cx, kind);
    }
    Ok(())
}

impl web::HistoryImpl for Web {
    fn length(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u32> {
        Ok(joint_length(cx.page))
    }

    fn scroll_restoration(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<ScrollRestoration> {
        Ok(cx.page.history.borrow().scroll_restoration)
    }

    fn set_scroll_restoration(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        value: ScrollRestoration,
    ) -> Fallible<()> {
        cx.page.history.borrow_mut().scroll_restoration = value;
        Ok(())
    }

    fn state(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<Value> {
        let history = cx.page.history.borrow();
        Ok(history.entries[history.index].state.clone())
    }

    fn go(cx: &mut Cx<'_>, _this: ObjectId, delta: i32) -> Fallible<()> {
        if delta == 0 {
            let current = cx.page.url.borrow().clone();
            if begin_navigation(cx, &current, "reload", "location", None, None, None) {
                return Ok(());
            }
            *cx.page.navigation.borrow_mut() = Some(NavigationRequest {
                reload: true,
                ..NavigationRequest::get(cx.page.url.borrow().clone(), true)
            });
        } else {
            queue_task(cx.page, "history traversal", move |cx| traverse(cx, delta));
        }
        Ok(())
    }

    fn back(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<()> {
        queue_task(cx.page, "history traversal", |cx| traverse(cx, -1));
        Ok(())
    }

    fn forward(cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<()> {
        queue_task(cx.page, "history traversal", |cx| traverse(cx, 1));
        Ok(())
    }

    fn push_state(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        data: Value,
        _unused: String,
        url: Option<String>,
    ) -> Fallible<()> {
        push_or_replace(cx, data, url, false, true)
    }

    fn replace_state(
        cx: &mut Cx<'_>,
        _this: ObjectId,
        data: Value,
        _unused: String,
        url: Option<String>,
    ) -> Fallible<()> {
        push_or_replace(cx, data, url, true, true)
    }
}
