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
    target: String,
    client: u64,
    session: String,
    stop: Arc<AtomicBool>,
}
type Busy = Arc<Mutex<Option<Executing>>>;
type Answer = Result<(Vec<V>, bool)>;
enum Work {
    Connect(u64, Option<String>, mpsc::Sender<Answer>),
    Command(u64, V),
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

fn run(mut options: Options, queue: mpsc::Receiver<Work>, busy: Busy) {
    let mut clients: HashMap<u64, Client> = HashMap::new();
    let mut browser = None;
    let startup = options.no_first_page;
    while let Ok(item) = queue.recv() {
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
                if let Some(client) = clients.remove(&id)
                    && let Some(shared) = browser.as_mut()
                {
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
                let scope = c.attached.get(sid).unwrap_or(&c.b.current).clone();
                let stop = Arc::new(AtomicBool::new(false));
                c.interrupt = Some(stop.clone());
                *busy.lock().unwrap_or_else(|e| e.into_inner()) = Some(Executing {
                    target: scope,
                    client: id,
                    session: sid.into(),
                    stop,
                });
                let messages = c.handle(message);
                *busy.lock().unwrap_or_else(|e| e.into_inner()) = None;
                c.interrupt = None;
                std::mem::swap(shared, &mut c.b);
                let _ = client.answers.send(Ok((messages, c.end)));
            }
        }
    }
}

impl Peer {
    fn submit(&self, value: V) -> Result<()> {
        if let Some(active) = self
            .worker
            .executing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let method = value["method"].as_str().unwrap_or("");
            let same_session = active.client == self.id
                && active.session == value["sessionId"].as_str().unwrap_or("");
            let closing = match method {
                "Target.closeTarget" => value["params"]["targetId"] == active.target,
                "Page.close" | "Page.crash" | "Runtime.terminateExecution" => same_session,
                _ => false,
            };
            if closing {
                active.stop.store(true, Ordering::Release);
            }
        }
        self.worker
            .commands
            .send(Work::Command(self.id, value))
            .map_err(|_| anyhow::anyhow!("busy: browser queue full"))
    }
}

pub(super) fn serve(state: &State, path: &str, mut ws: WebSocket<TcpStream>) -> Result<()> {
    let direct = path.strip_prefix("/devtools/page/").map(str::to_owned);
    let peer = state.cdp_hub.connect(state, direct)?;
    let normal = ws.get_ref().read_timeout()?;
    let mut pending = 0usize;
    let mut waiting = false;
    loop {
        if pending > 0 {
            match peer.answers.recv_timeout(Duration::from_millis(2)) {
                Ok(answer) => {
                    let (messages, end) = answer?;
                    for msg in messages {
                        ws.write(Message::Text(msg.to_string().into()))?;
                    }
                    ws.flush()?;
                    pending -= 1;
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
        if waiting != (pending > 0) {
            waiting = pending > 0;
            ws.get_ref().set_read_timeout(if waiting {
                Some(Duration::from_millis(6))
            } else {
                normal
            })?;
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e))
                if waiting && matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) =>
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
        peer.submit(request).context("submitting browser command")?;
        pending += 1;
    }
    let _ = ws.close(None);
    Ok(())
}
