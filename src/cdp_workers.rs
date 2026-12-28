//! Flattened CDP sessions for dedicated workers. A worker lives in the
//! owning page's event loop but its heap never becomes a page context.
use super::*;
use catpaw_engine::{FrameId, ScopeId};

#[derive(Clone)]
pub(super) struct Session {
    pub(super) target: String,
    pub(super) key: u32,
    pub(super) epoch: u64,
    pub(super) url: url::Url,
    parent: String,
    frame: String,
}

impl Session {
    fn id(&self) -> String {
        format!("worker-{}", self.epoch)
    }

    fn info(&self, browser: &Browser) -> V {
        json!({"targetId":self.id(),"type":"worker","url":self.url.as_str(),
            "title":self.url.as_str(), "parentFrameId":self.frame,
            "browserContextId":browser.groups.get(&self.target).cloned().unwrap_or_default(),
            "attached":true,"canAccessOpener":false})
    }
}

#[derive(Default)]
pub(super) struct Workers {
    pub(super) sessions: HashMap<String, Session>,
    auto: HashMap<String, String>,
    detached: HashSet<(String, u64)>,
}

impl Connection {
    pub(super) fn session_page(&self, sid: &str) -> Option<&String> {
        self.attached
            .get(sid)
            .or_else(|| self.workers.sessions.get(sid).map(|w| &w.target))
    }

    pub(super) fn workers_enabled(&self) -> bool {
        !self.workers.auto.is_empty()
    }
    pub(super) fn auto_workers(&mut self, enabled: bool) {
        if enabled {
            self.workers
                .auto
                .insert(self.sid.clone(), self.b.current.clone());
        } else {
            self.release_workers(&self.sid.clone());
        }
    }

    pub(super) fn release_workers(&mut self, parent: &str) {
        self.workers.auto.remove(parent);
        self.workers.detached.retain(|(p, _)| p != parent);
        let children = self
            .workers
            .sessions
            .iter()
            .filter(|(_, w)| w.parent == parent)
            .map(|(s, _)| s.clone())
            .collect::<Vec<_>>();
        for sid in children {
            self.detach_worker(&sid, false);
        }
    }

    pub(super) fn detach_worker(&mut self, sid: &str, manual: bool) -> bool {
        let Some(w) = self.workers.sessions.remove(sid) else {
            return false;
        };
        if manual {
            self.workers.detached.insert((w.parent.clone(), w.epoch));
        }
        self.release_session(sid);
        self.send(
            &w.parent,
            "Target.detachedFromTarget",
            json!({"sessionId":sid,"targetId":w.id()}),
        );
        true
    }

    /// Called after a page turn, including turns with no incoming command.
    /// Do not select another tab, create a blank page or replay any script.
    pub(super) fn sync_workers(&mut self) {
        if self.workers.auto.is_empty() {
            return;
        }
        let mut current = HashMap::new();
        for (parent, target) in &self.workers.auto {
            let (owner, root) = self
                .b
                .popups
                .get(target)
                .map_or((target, FrameId(0)), |popup| (&popup.tab, popup.frame));
            let Some(tab) = self.b.tabs.get(owner) else {
                continue;
            };
            let crate::page::Content::Live(page) = &tab.content else {
                continue;
            };
            let list = page.workers();
            if list.is_empty() {
                continue;
            }
            let mut frames = HashSet::from([root]);
            for frame in page.frames() {
                if !frame.popup && frame.parent.is_some_and(|id| frames.contains(&id)) {
                    frames.insert(frame.id);
                }
            }
            for worker in list {
                if !worker.dedicated {
                    continue;
                }
                let frame = match worker.owner {
                    ScopeId::Frame(id)
                        if frames.contains(&id) && !self.workers.sessions.contains_key(parent) =>
                    {
                        if id == root {
                            target.clone()
                        } else {
                            format!("{target}:child:{}", id.0)
                        }
                    }
                    ScopeId::Worker(key) => {
                        let Some(outer) = self.workers.sessions.get(parent) else {
                            continue;
                        };
                        if key != outer.key
                            || page
                                .worker_state(key)
                                .is_none_or(|s| s.epoch != outer.epoch)
                        {
                            continue;
                        }
                        outer.frame.clone()
                    }
                    _ => continue,
                };
                let Some(state) = page.worker_state(worker.key) else {
                    continue;
                };
                current.insert(
                    (parent.clone(), state.epoch),
                    Session {
                        target: target.clone(),
                        parent: parent.clone(),
                        frame,
                        epoch: state.epoch,
                        key: worker.key,
                        url: worker.url,
                    },
                );
            }
        }
        self.workers.detached.retain(|k| current.contains_key(k));
        let mut retired = vec![];
        for (sid, w) in &self.workers.sessions {
            if current.remove(&(w.parent.clone(), w.epoch)).is_none() {
                retired.push(sid.clone());
            }
        }
        for sid in retired {
            self.detach_worker(&sid, false);
        }
        let mut created = current.into_iter().collect::<Vec<_>>();
        created.sort_by_key(|(_, w)| w.epoch);
        for (key, w) in created {
            if self.workers.detached.contains(&key) || !self.workers.auto.contains_key(&w.parent) {
                continue;
            }
            let sid = self.b.id("worker-session-");
            self.send(
                &w.parent,
                "Target.attachedToTarget",
                json!({"sessionId":sid,"targetInfo":w.info(&self.b),"waitingForDebugger":false}),
            );
            self.workers.sessions.insert(sid, w);
        }
        for (sid, w) in self.workers.sessions.clone() {
            if !self.runtimes.contains(&sid) {
                continue;
            }
            let owner = self
                .b
                .popups
                .get(&w.target)
                .map_or(&w.target, |p| &p.tab)
                .clone();
            let Some(tab) = self.b.tabs.get_mut(&owner) else {
                continue;
            };
            let crate::page::Content::Live(page) = &mut tab.content else {
                continue;
            };
            if page
                .worker_state(w.key)
                .is_none_or(|p| p.console_len() == 0)
            {
                continue;
            }
            let key = self.b.id("worker-console-");
            let scope = ScopeId::Worker(w.key);
            let Some(tab) = self.b.tabs.get_mut(&owner) else {
                continue;
            };
            let crate::page::Content::Live(page) = &mut tab.content else {
                continue;
            };
            let messages = Self::console_records(page, scope, &key);
            self.report_console(&sid, messages);
        }
    }

    pub(super) fn worker_command(&mut self, m: &str, p: &V, w: Session) -> Result<V> {
        let page = self.b.tab_mut()?.live()?;
        ensure!(
            page.worker_state(w.key).is_some_and(|s| s.epoch == w.epoch),
            "Worker context was destroyed"
        );
        if m.starts_with("Runtime.") {
            for id in ["executionContextId", "contextId"] {
                ensure!(
                    p[id].is_null() || p[id] == 1,
                    "Unknown worker execution context"
                );
            }
            ensure!(
                p["uniqueContextId"].is_null() || p["uniqueContextId"] == w.id(),
                "Unknown worker execution context"
            );
        }
        match m {
            "Runtime.enable" => {
                if self.runtimes.insert(self.sid.clone()) {
                    self.event(
                        "Runtime.executionContextCreated",
                        json!({"context":{
                            "id":1,"uniqueId":w.id(),"origin":w.url.origin().ascii_serialization(),
                            "name":w.url.as_str(),"auxData":{"isDefault":true,"type":"default"}
                        }}),
                    );
                    self.event("Inspector.workerScriptLoaded", json!({}));
                }
            }
            "Runtime.disable"
            | "Runtime.evaluate"
            | "Runtime.callFunctionOn"
            | "Runtime.getProperties"
            | "Runtime.releaseObject"
            | "Runtime.releaseObjectGroup"
            | "Runtime.awaitPromise"
            | "Runtime.runIfWaitingForDebugger" => return self.runtime(m, p),
            "Target.setAutoAttach" => self.auto_workers(p["autoAttach"] == true),
            "Target.getTargetInfo" => return Ok(json!({"targetInfo":w.info(&self.b)})),
            "Runtime.discardConsoleEntries" => {
                if let Some(state) = page.worker_state(w.key) {
                    state.take_console_messages();
                    state.take_inspector_values();
                }
                self.runtime(
                    "Runtime.releaseObjectGroup",
                    &json!({"objectGroup":"console"}),
                )?;
            }
            _ => bail!("unknown method {m}"),
        }
        Ok(json!({}))
    }
}
