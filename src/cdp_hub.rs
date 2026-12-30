//! One browser actor per controller, with a separate protocol session table
//! for each client. Boa realms never move across threads. The socket can keep
//! reading close/terminate commands while another command is executing.
use super::{Connection, Message, Result, State, TcpStream, V, WebSocket, json};
use crate::server::Options;
use anyhow::Context;
use std::{
    collections::HashMap,
    io::ErrorKind,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Default)]
pub(crate) struct Hub {
    worker: Mutex<Option<Worker>>,
    next: AtomicU64,
}

struct Executing {
    group: String,
    target: String,
    client: u64,
    session: String,
    stop: Arc<AtomicBool>,
    dialog: Option<mpsc::SyncSender<(bool, Option<String>)>>,
}
type Busy = Arc<Mutex<Option<Executing>>>;
// A dialog event can precede the reply to the command that opened it.
pub(super) type Answer = Result<(Vec<V>, bool, bool)>;
enum Work {
    Connect(u64, Option<String>, mpsc::Sender<Answer>),
    Command(u64, V),
    Acknowledged(u64, V),
    Disconnect(u64),
}

#[derive(Clone)]
struct Worker {
    commands: mpsc::SyncSender<Work>,
    executing: Busy,
}

struct Client {
    direct: Option<String>,
    connection: Connection,
    answers: mpsc::Sender<Answer>,
}

struct Peer {
    id: u64,
    worker: Worker,
    answers: mpsc::Receiver<Answer>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        if let Some(active) = self
            .worker
            .executing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            && active.client == self.id
        {
            active.dialog.take();
        }
        let _ = self.worker.commands.send(Work::Disconnect(self.id));
    }
}

impl Hub {
    fn connect(&self, state: &State, direct: Option<String>) -> Result<Peer> {
        let mut owner = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (out, answers) = mpsc::channel();
        let worker = if let Some(worker) = owner.as_ref() {
            worker.clone()
        } else {
            let (commands, queue) = mpsc::sync_channel(128);
            let executing = Busy::default();
            let options = state.opts.clone();
            let busy = executing.clone();
            std::thread::Builder::new()
                .name("browser-controller".into())
                .stack_size(crate::STACK)
                .spawn(move || run(options, queue, busy))?;
            let worker = Worker {
                commands,
                executing,
            };
            *owner = Some(worker.clone());
            worker
        };
        worker
            .commands
            .send(Work::Connect(id, direct, out))
            .map_err(|_| anyhow::anyhow!("Browser controller stopped"))?;
        Ok(Peer {
            id,
            worker,
            answers,
        })
    }
}

/// One collection opportunity after a burst of controller work. Only arm a
/// timer for a substantial heap. Continuous traffic and pending browser
/// deadlines take priority over idle work.
#[derive(Default)]
struct IdleCollection {
    dirty: bool,
    last: Option<std::time::Instant>,
}

impl IdleCollection {
    const MIN_BYTES: usize = 4 * 1024 * 1024;
    const QUIET: Duration = Duration::from_millis(1500);
    const INTERVAL: Duration = Duration::from_secs(15);

    fn command(&mut self, method: &str) {
        match method {
            "HeapProfiler.collectGarbage" => self.dirty = false,
            "Runtime.getHeapUsage" | "Browser.getVersion" | "Target.getTargets" => {}
            _ => self.dirty = true,
        }
    }

    fn wait(&mut self, bytes: usize, now: std::time::Instant) -> Option<Duration> {
        if !self.dirty || bytes < Self::MIN_BYTES {
            self.dirty = false;
            return None;
        }
        let remaining = self.last.map_or(Duration::ZERO, |last| {
            Self::INTERVAL.saturating_sub(now.saturating_duration_since(last))
        });
        Some(Self::QUIET.max(remaining))
    }

    fn collected(&mut self, now: std::time::Instant) {
        self.dirty = false;
        self.last = Some(now);
    }
}

fn run(mut options: Options, queue: mpsc::Receiver<Work>, busy: Busy) {
    let queue = std::rc::Rc::new(queue);
    let backlog = std::rc::Rc::new(std::cell::RefCell::new(std::collections::VecDeque::new()));
    let mut clients: HashMap<u64, Client> = HashMap::new();
    let mut browser = None;
    let startup = options.no_first_page;
    let mut idle = IdleCollection::default();
    loop {
        let mut deadline = None;
        if let Some(shared) = browser.as_mut() {
            let (active, batches) = super::network::poll_controller(shared);
            if active {
                deadline = Some(std::time::Instant::now() + Duration::from_millis(10));
            }
            for client in clients.values_mut() {
                let messages = client
                    .connection
                    .socket_messages(&batches, client.direct.as_deref());
                if !messages.is_empty() {
                    let _ = client.answers.send(Ok((messages, false, false)));
                }
                if client.connection.workers_enabled() || !client.connection.intercepts.is_empty() {
                    let c = &mut client.connection;
                    std::mem::swap(shared, &mut c.b);
                    c.sync_workers();
                    c.poll_routes();
                    std::mem::swap(shared, &mut c.b);
                    if !c.events.is_empty() {
                        let _ =
                            client
                                .answers
                                .send(Ok((std::mem::take(&mut c.events), false, false)));
                    }
                }
                if client.connection.evaluations.is_empty() {
                    continue;
                }
                for (_, response) in client.connection.ready_evaluations(Some(shared)) {
                    let _ = client.answers.send(Ok((vec![response], false, true)));
                }
                for wait in &client.connection.evaluations {
                    deadline = Some(
                        deadline.map_or(wait.until, |d: std::time::Instant| d.min(wait.until)),
                    );
                }
            }
        }
        let next = backlog.borrow_mut().pop_front();
        let item = if let Some(work) = next {
            work
        } else if let Some(deadline) = deadline {
            match queue.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            {
                Ok(item) => item,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else if idle.dirty
            && let Some(wait) = idle.wait(
                boa_engine::gc::managed_heap_bytes().0,
                std::time::Instant::now(),
            )
        {
            match queue.recv_timeout(wait) {
                Ok(work) => work,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // No script, modal dialog or protocol callback is on the
                    // stack. The actor still owns all reachable tab roots.
                    super::collect_quiescent_heap();
                    idle.collected(std::time::Instant::now());
                    continue;
                }
            }
        } else {
            let Ok(item) = queue.recv() else { break };
            item
        };
        match item {
            Work::Connect(id, direct, answers) => {
                // Only the first connection creates an initial page. Later
                // connections borrow the same browser for each command.
                options.no_first_page = startup || browser.is_some();
                let mut connection = match Connection::new(&options, None) {
                    Ok(v) => v,
                    Err(error) => {
                        let _ = answers.send(Err(error));
                        continue;
                    }
                };
                if browser.is_none() {
                    browser = Some(std::mem::replace(
                        &mut connection.b,
                        crate::browser::Browser::new(options.private(), options.allow_local_files),
                    ));
                }
                clients.insert(
                    id,
                    Client {
                        connection,
                        answers,
                        direct,
                    },
                );
            }
            Work::Disconnect(id) => {
                if let Some(mut client) = clients.remove(&id)
                    && let Some(shared) = browser.as_mut()
                {
                    std::mem::swap(shared, &mut client.connection.b);
                    for sid in client
                        .connection
                        .intercepts
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                    {
                        client.connection.release_routes(&sid);
                    }
                    std::mem::swap(shared, &mut client.connection.b);
                    let groups = client.connection.dispose_on_detach;
                    let closing: Vec<String> = shared
                        .groups
                        .iter()
                        .filter(|(_, group)| groups.contains(*group))
                        .map(|(id, _)| id.clone())
                        .collect();
                    for target in closing {
                        let _ = shared.close(&target);
                        for peer in clients.values_mut() {
                            let attached: Vec<_> = peer
                                .connection
                                .attached
                                .iter()
                                .filter(|(_, name)| **name == target)
                                .map(|(session, _)| session.clone())
                                .collect();
                            for session in attached {
                                peer.connection.attached.remove(&session);
                                peer.connection.release_session(&session);
                            }
                            if peer.connection.discover {
                                peer.connection
                                    .root("Target.targetDestroyed", json!({"targetId":target}));
                            }
                        }
                    }
                    for group in groups {
                        shared.contexts.remove(&group);
                    }
                }
            }
            Work::Acknowledged(id, reply) => {
                if let Some(client) = clients.get(&id) {
                    let _ = client.answers.send(Ok((vec![reply], false, true)));
                }
            }
            Work::Command(id, message) => {
                let Some(client) = clients.get_mut(&id) else {
                    continue;
                };
                let Some(shared) = browser.as_mut() else {
                    continue;
                };
                let c = &mut client.connection;
                std::mem::swap(shared, &mut c.b);
                let sid = message["sessionId"].as_str().unwrap_or("");
                if sid.is_empty()
                    && let Some(tab) = &client.direct
                    && c.b.tabs.contains_key(tab)
                {
                    let _ = c.b.switch(tab);
                }
                let scope = c.session_page(sid).unwrap_or(&c.b.current).clone();
                let stop = Arc::new(AtomicBool::new(false));
                c.interrupt = Some(stop.clone());
                *busy.lock().unwrap_or_else(|e| e.into_inner()) = Some(Executing {
                    target: scope.clone(),
                    group: c.b.groups.get(&scope).cloned().unwrap_or_default(),
                    client: id,
                    dialog: None,
                    session: sid.into(),
                    stop,
                });
                // The command can replace or close its document. Keep the
                // dialog handler scoped to that original page without keeping
                // its listeners, ports and observers alive across navigation.
                let dialog_page = if c.enabled.contains(&format!("{sid}:page")) {
                    c.b.tabs
                        .get_mut(&scope)
                        .and_then(|tab| tab.live().ok())
                        .map(|page| std::rc::Rc::downgrade(page.state()))
                } else {
                    None
                };
                let siblings = dialog_page
                    .as_ref()
                    .and_then(|_| {
                        super::modal::Siblings::park(
                            c,
                            &options,
                            &scope,
                            message["method"].as_str().unwrap_or(""),
                        )
                    })
                    .map(|side| std::rc::Rc::new(std::cell::RefCell::new(side)));
                if let Some(page) = dialog_page.as_ref().and_then(std::rc::Weak::upgrade) {
                    let siblings = siblings.clone();
                    let backlog = backlog.clone();
                    let queue = queue.clone();
                    let answers = client.answers.clone();
                    let busy = busy.clone();
                    let sid = sid.to_string();
                    let url = page.url.borrow().to_string();
                    let timeout = Duration::from_millis(options.timeout);
                    *page.dialog_callback.borrow_mut() = Some(std::rc::Rc::new(
                        move |kind, text, default| {
                            use catpaw_web::page::DialogAnswer;
                            let (send, recv) = mpsc::sync_channel(1);
                            if let Some(active) =
                                busy.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
                            {
                                active.dialog = Some(send);
                            }
                            let emit = |method: &str, params: V| {
                                let mut evt = json!({"method":method,"params":params});
                                if !sid.is_empty() {
                                    evt["sessionId"] = sid.clone().into();
                                }
                                answers.send(Ok((vec![evt], false, false))).is_ok()
                            };
                            let shown = emit(
                                "Page.javascriptDialogOpening",
                                json!({"frameId":scope,"url":url,
                            "type":kind,"message":text,"defaultPrompt":default,"hasBrowserHandler":true}),
                            );
                            let (accept, response) = if shown {
                                if let Some(siblings) = &siblings {
                                    let start = std::time::Instant::now();
                                    loop {
                                        let left = timeout.saturating_sub(start.elapsed());
                                        if left.is_zero() {
                                            break (false, None);
                                        }
                                        match recv.recv_timeout(left.min(Duration::from_millis(4)))
                                        {
                                            Ok(answer) => break answer,
                                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                                break (false, None);
                                            }
                                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                                        }
                                        let mut side = siblings.borrow_mut();
                                        side.poll(&answers);
                                        if backlog.borrow().len() >= 128 {
                                            continue;
                                        }
                                        match queue.try_recv() {
                                            Ok(Work::Command(client, v))
                                                if client == id && side.accepts(&v) =>
                                            {
                                                side.command(v, &answers);
                                            }
                                            Ok(work) => backlog.borrow_mut().push_back(work),
                                            Err(mpsc::TryRecvError::Empty) => {}
                                            Err(mpsc::TryRecvError::Disconnected) => {
                                                break (false, None);
                                            }
                                        }
                                    }
                                } else {
                                    recv.recv_timeout(timeout).unwrap_or_default()
                                }
                            } else {
                                (false, None)
                            };
                            if let Some(active) =
                                busy.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
                            {
                                active.dialog = None;
                            }
                            let input = response.unwrap_or_else(|| default.into());
                            emit(
                                "Page.javascriptDialogClosed",
                                json!({"frameId":scope,"result":accept,"userInput":if accept{input.as_str()}else{""}}),
                            );
                            match (accept, kind) {
                                (false, _) => DialogAnswer::Dismissed,
                                (true, "prompt") => DialogAnswer::Text(input),
                                (true, _) => DialogAnswer::Accepted,
                            }
                        },
                    ));
                }
                let outstanding = c.evaluations.len();
                idle.command(message["method"].as_str().unwrap_or_default());
                let messages = c.handle(message);
                let complete = c.evaluations.len() == outstanding;
                if let Some(page) = dialog_page.as_ref().and_then(std::rc::Weak::upgrade) {
                    page.dialog_callback.borrow_mut().take();
                }
                if let Some(side) = siblings {
                    std::rc::Rc::into_inner(side)
                        .expect("dialog callback released")
                        .into_inner()
                        .restore(c);
                }
                *busy.lock().unwrap_or_else(|e| e.into_inner()) = None;
                c.interrupt = None;
                std::mem::swap(shared, &mut c.b);
                let _ = client.answers.send(Ok((messages, c.end, complete)));
            }
        }
    }
}

impl Peer {
    fn submit(&self, value: V) -> Result<()> {
        let mut answered = false;
        if let Some(active) = self
            .worker
            .executing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            let method = value["method"].as_str().unwrap_or("");
            let same_session = active.client == self.id
                && active.session == value["sessionId"].as_str().unwrap_or("");
            let closing = match method {
                "Target.closeTarget" => value["params"]["targetId"] == active.target,
                "Target.disposeBrowserContext" => {
                    active.client == self.id
                        && !active.group.is_empty()
                        && value["params"]["browserContextId"] == active.group
                }
                "Page.close" | "Page.crash" | "Page.stopLoading" | "Runtime.terminateExecution" => {
                    same_session
                }
                _ => false,
            };
            if closing {
                active.dialog.take();
                active.stop.store(true, Ordering::Release);
            } else if method == "Page.handleJavaScriptDialog"
                && same_session
                && let Some(accept) = value["params"]["accept"].as_bool()
                && let Some(sender) = active.dialog.take()
            {
                answered = sender
                    .try_send((
                        accept,
                        value["params"]["promptText"].as_str().map(str::to_owned),
                    ))
                    .is_ok();
            }
        }
        self.worker
            .commands
            .send(if answered {
                let mut reply = json!({"id":value["id"],"result":{}});
                if let Some(sid) = value.get("sessionId") {
                    reply["sessionId"] = sid.clone();
                }
                Work::Acknowledged(self.id, reply)
            } else {
                Work::Command(self.id, value)
            })
            .map_err(|_| anyhow::anyhow!("busy: browser queue full"))
    }
}

pub(super) fn serve(state: &State, path: &str, ws: WebSocket<TcpStream>) -> Result<()> {
    let direct = path.strip_prefix("/devtools/page/").map(str::to_owned);
    let peer = state.cdp_hub.connect(state, direct)?;
    serve_messages(ws, &peer.answers, |value| peer.submit(value), None)
}

/// An unresolved Runtime promise must leave the socket available for a
/// second command that delivers the input or completes the page action.
pub(super) fn serve_messages(
    mut ws: WebSocket<TcpStream>,
    answers: &mpsc::Receiver<Answer>,
    mut submit: impl FnMut(V) -> Result<()>,
    timeout: Option<Duration>,
) -> Result<()> {
    let normal = ws.get_ref().read_timeout()?;
    let mut last_progress = std::time::Instant::now();
    let mut pending = 0usize;
    let mut waiting = false;
    let mut observers = std::collections::HashSet::new();
    loop {
        let polling = pending > 0 || !observers.is_empty();
        if polling {
            if pending > 0 && timeout.is_some_and(|budget| last_progress.elapsed() >= budget) {
                anyhow::bail!("timeout: waiting for page target");
            }
            // A network observer alone should not delay the next command.
            // With replies outstanding, sleep on the answer channel and
            // probe the socket without an additional blocking read.
            let pause = if pending == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(1)
            };
            match answers.recv_timeout(pause) {
                Ok(answer) => {
                    let (messages, end, complete) = answer?;
                    last_progress = std::time::Instant::now();
                    for msg in messages {
                        ws.write(Message::Text(msg.to_string().into()))?;
                    }
                    ws.flush()?;
                    if complete {
                        pending -= 1;
                    }
                    if end {
                        break;
                    }
                    continue;
                }
                // Apply backpressure without losing commands or reordering
                // replies when the client pipelines a large burst.
                Err(mpsc::RecvTimeoutError::Timeout) if pending >= 96 => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    anyhow::bail!("Browser controller stopped")
                }
            }
        }
        let watch_idle = pending == 0 && !observers.is_empty();
        if waiting != watch_idle {
            waiting = watch_idle;
            ws.get_ref().set_read_timeout(if waiting {
                Some(Duration::from_millis(6))
            } else {
                normal
            })?;
        }
        let incoming = if pending > 0 {
            ws.get_ref().set_nonblocking(true)?;
            let result = ws.read();
            ws.get_ref().set_nonblocking(false)?;
            result
        } else {
            ws.read()
        };
        let msg = match incoming {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e))
                if polling && matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) =>
            {
                continue;
            }
            Err(_) => break,
        };
        if msg.is_close() {
            break;
        }
        if !msg.is_text() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<V>(msg.to_text()?) else {
            ws.send(Message::Text(
                json!({"id":null,"error":{"code":-32700,"message":"Parse error"}})
                    .to_string()
                    .into(),
            ))?;
            continue;
        };
        if pending == 0 {
            last_progress = std::time::Instant::now();
        }
        let session = request["sessionId"].as_str().unwrap_or_default();
        match request["method"].as_str() {
            Some("Network.enable") => {
                observers.insert(session.to_string());
            }
            Some("Network.disable") => {
                observers.remove(session);
            }
            Some("Target.detachFromTarget") => {
                if let Some(id) = request["params"]["sessionId"].as_str() {
                    observers.remove(id);
                }
            }
            _ => {}
        }
        submit(request).context("submitting browser command")?;
        pending += 1;
    }
    let _ = ws.close(None);
    Ok(())
}

#[cfg(test)]
mod idle_tests {
    use super::IdleCollection;
    use std::time::{Duration, Instant};

    #[test]
    fn idle_collection_only_arms_for_a_large_active_heap() {
        let mut idle = IdleCollection::default();
        let now = Instant::now();
        let large = IdleCollection::MIN_BYTES;
        assert_eq!(idle.wait(large, now), None);
        idle.command("Runtime.evaluate");
        assert_eq!(idle.wait(large - 1, now), None);
        idle.command("Runtime.getHeapUsage");
        assert_eq!(idle.wait(large, now), None);
        idle.command("Runtime.callFunctionOn");
        idle.command("Runtime.getHeapUsage");
        assert_eq!(idle.wait(large, now), Some(IdleCollection::QUIET));
        idle.command("HeapProfiler.collectGarbage");
        assert_eq!(idle.wait(large, now), None);
    }

    #[test]
    fn idle_collection_is_one_shot_and_rate_limited() {
        let mut idle = IdleCollection::default();
        let now = Instant::now();
        let large = IdleCollection::MIN_BYTES * 2;
        idle.command("Page.navigate");
        assert_eq!(idle.wait(large, now), Some(IdleCollection::QUIET));
        idle.collected(now);
        assert_eq!(idle.wait(large, now), None);
        idle.command("Runtime.evaluate");
        let elapsed = Duration::from_secs(3);
        assert_eq!(
            idle.wait(large, now + elapsed),
            Some(IdleCollection::INTERVAL - elapsed)
        );
        assert_eq!(
            idle.wait(large, now + IdleCollection::INTERVAL),
            Some(IdleCollection::QUIET)
        );
    }
}
