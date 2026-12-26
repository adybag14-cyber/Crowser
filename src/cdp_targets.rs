//! Page targets opened through the HTTP discovery API. Each target has an
//! independent browser thread so its DOM and Boa heap survive a reconnect.
//! Only JSON messages and page metadata cross the thread boundary.
use super::{Connection, Request, Response, State};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

type Reply = mpsc::Sender<(Vec<V>, bool)>;
enum Action {
    Run(V, Reply),
    Close,
}

#[derive(Clone)]
pub(super) struct Target {
    commands: mpsc::SyncSender<Action>,
    alive: Arc<AtomicBool>,
    info: Arc<Mutex<V>>,
}
struct Lifetime(Arc<AtomicBool>);
impl Drop for Lifetime {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Target {
    pub(super) fn run(&self, request: V, timeout: u64) -> Result<(Vec<V>, bool)> {
        ensure!(
            self.alive.load(Ordering::Acquire),
            "not_found: target closed"
        );
        let (tx, rx) = mpsc::channel();
        self.commands
            .try_send(Action::Run(request, tx))
            .map_err(|_| anyhow::anyhow!("busy: page target unavailable"))?;
        rx.recv_timeout(Duration::from_millis(timeout))
            .context("timeout: waiting for page target")
    }
}

#[derive(Default)]
struct Registry {
    clients: BTreeMap<String, Target>,
    active: String,
    initial_closed: bool,
}

#[derive(Default)]
pub(crate) struct Targets(Mutex<Registry>);

impl Targets {
    fn lock(&self) -> std::sync::MutexGuard<'_, Registry> {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .clients
            .retain(|_, v| v.alive.load(Ordering::Acquire));
        entries
    }
    pub(super) fn get(&self, name: &str) -> Option<Target> {
        self.lock().clients.get(name).cloned()
    }

    fn new_page(&self, state: &State, input: &str) -> Result<V> {
        let address = if input.is_empty() {
            "about:blank".to_string()
        } else if url::Url::parse(input).is_ok() {
            input.to_string()
        } else {
            percent_encoding::percent_decode_str(input)
                .decode_utf8()?
                .into_owned()
        };
        let url = crate::net::parse_url(&address)?;
        ensure!(
            url.scheme() != "file" || state.opts.allow_local_files,
            "blocked: local files disabled"
        );
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("internal: {e}"))?;
        let id = format!("page-{:032x}", u128::from_le_bytes(bytes));
        let (commands, queue) = mpsc::sync_channel(16);
        let (send, receive) = mpsc::channel();
        let info = Arc::new(Mutex::new(
            json!({"id":id,"type":"page","title":"","url":url.as_str(),
            "webSocketDebuggerUrl":state.ws(&format!("/devtools/page/{id}"))}),
        ));
        let alive = Arc::new(AtomicBool::new(true));
        {
            let mut entries = self.lock();
            ensure!(
                entries.clients.len() < state.opts.max_sessions,
                "busy: too many page targets"
            );
            entries.clients.insert(
                id.clone(),
                Target {
                    commands,
                    alive: alive.clone(),
                    info: info.clone(),
                },
            );
            entries.active = id.clone();
        }
        let lifetime = Lifetime(alive.clone());
        let mut options = state.opts.clone();
        options.start_url = Some(url.to_string());
        options.no_first_page = false;
        let timeout = Duration::from_millis(options.timeout);
        let meta = info.clone();
        std::thread::Builder::new()
            .name(id.clone())
            .stack_size(crate::STACK)
            .spawn(move || {
                let _lifetime = lifetime;
                let mut page = match Connection::new(&options, Some(id)) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = send.send(Err(e));
                        return;
                    }
                };
                let refresh = |c: &Connection| {
                    if let Ok(tab) = c.b.tab() {
                        let mut entry = meta.lock().unwrap_or_else(|e| e.into_inner());
                        entry["title"] = tab.title().into();
                        entry["url"] = tab.url.as_str().into();
                    }
                };
                refresh(&page);
                if send.send(Ok(())).is_err() {
                    return;
                }
                while let Ok(Action::Run(command, reply)) =
                    queue.recv_timeout(Duration::from_secs(900))
                {
                    if !alive.load(Ordering::Acquire) {
                        break;
                    }
                    let messages = page.handle(command);
                    refresh(&page);
                    let end = page.end || page.b.tabs.is_empty();
                    let _ = reply.send((messages, end));
                    if end {
                        break;
                    }
                }
            })?;
        receive
            .recv_timeout(timeout)
            .context("timeout: creating target")??;
        let result = info.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(result)
    }

    pub(super) fn respond(&self, state: &State, request: &Request, path: &str) -> Result<Response> {
        if path == "/json/new" {
            if request.method != "PUT" {
                return Ok(Response::json(405, json!({"error":"use PUT"})));
            }
            return Ok(Response::json(
                200,
                self.new_page(state, &request.raw_query)?,
            ));
        }
        let mut entries = self.lock();
        let initial = !state.opts.no_first_page && !entries.initial_closed;
        if matches!(path, "/json" | "/json/list") {
            let mut pages = Vec::new();
            if initial {
                pages.push(json!({"type":"page","title":"","id":"tab-1",
                    "url":state.opts.start_url.as_deref().unwrap_or("about:blank"),
                    "webSocketDebuggerUrl":state.ws("/devtools/page/tab-1")}));
            }
            for page in entries.clients.values() {
                pages.push(page.info.lock().unwrap_or_else(|e| e.into_inner()).clone());
            }
            pages.sort_by_key(|v| v["id"].as_str() != Some(&entries.active));
            return Ok(Response::json(200, pages.into()));
        }
        if let Some(id) = path.strip_prefix("/json/activate/") {
            ensure!(
                (initial && id == "tab-1") || entries.clients.contains_key(id),
                "not_found: unknown page target"
            );
            entries.active = id.to_string();
            return Ok(Response::json(200, json!("Target activated")));
        }
        if let Some(id) = path.strip_prefix("/json/close/") {
            if initial && id == "tab-1" {
                entries.initial_closed = true;
            } else {
                let target = entries
                    .clients
                    .remove(id)
                    .context("not_found: unknown page target")?;
                target.alive.store(false, Ordering::Release);
                let _ = target.commands.try_send(Action::Close);
            }
            return Ok(Response::json(200, json!("Target is closing")));
        }
        bail!("not_found: unknown discovery endpoint")
    }
}
