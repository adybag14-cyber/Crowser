//! A synchronous JS dialog pauses the calling renderer. The thread may
//! still service other independent tabs on the same flattened connection.
//! Borrow these tabs before entering JS so no command can re-enter the
//! suspended Boa context or obtain a second mutable reference to its tab.
use super::*;
use std::sync::mpsc::Sender;

pub(super) struct Siblings {
    controller: Connection,
    processed: bool,
}
impl Siblings {
    pub(super) fn park(
        c: &mut Connection,
        options: &crate::server::Options,
        target: &str,
        method: &str,
    ) -> Option<Self> {
        if c.b.tabs.len() < 2
            || !c.b.tabs.contains_key(target)
            || !(method.starts_with("Input.")
                || matches!(
                    method,
                    "Runtime.callFunctionOn" | "Runtime.evaluate" | "DOM.focus"
                ))
        {
            return None;
        }
        let sessions = c
            .attached
            .iter()
            .filter(|(sid, tab)| {
                *tab != target
                    && c.b.tabs.contains_key(*tab)
                    && !c.b.crashed.contains(*tab)
                    && !c.intercepts.contains_key(*sid)
                    && !c.b.popups.values().any(|popup| popup.tab == **tab)
                    && !c
                        .workers
                        .sessions
                        .values()
                        .any(|worker| worker.target == **tab)
            })
            .map(|(sid, tab)| (sid.clone(), tab.clone()))
            .collect::<Vec<_>>();
        if sessions.is_empty() {
            return None;
        }
        c.b.switch(target).ok()?;
        let mut settings = options.clone();
        settings.no_first_page = true;
        let mut other = Connection::new(&settings, None).ok()?;
        other.client_scope = c.client_scope;
        other.start = c.start;
        other.b.contexts.clear();
        other.b.config = c.b.config.clone();
        other.b.serial = c.b.serial.saturating_add(1 << 32);
        for (sid, tab) in sessions {
            c.b.lend_tab(&tab, &mut other.b);
            if let Some(worlds) = c.worlds.get(&sid) {
                other.worlds.insert(sid.clone(), worlds.clone());
            }
            if c.runtimes.contains(&sid) {
                other.runtimes.insert(sid.clone());
            }
            if let Some(loader) = c.loaders.get(&tab) {
                other.loaders.insert(tab.clone(), loader.clone());
            }
            let prefix = format!("{sid}:");
            other
                .enabled
                .extend(c.enabled.iter().filter(|k| k.starts_with(&prefix)).cloned());
            other.attached.insert(sid, tab);
        }
        Some(Self {
            controller: other,
            processed: false,
        })
    }
    pub(super) fn accepts(&self, cmd: &V) -> bool {
        let Some(sid) = cmd["sessionId"].as_str() else {
            return false;
        };
        let method = cmd["method"].as_str().unwrap_or("");
        self.controller.attached.contains_key(sid)
            && (matches!(
                method,
                "Page.navigate"
                    | "Page.reload"
                    | "Page.getFrameTree"
                    | "Page.getLayoutMetrics"
                    | "Page.getNavigationHistory"
                    | "Page.captureScreenshot"
                    | "Page.createIsolatedWorld"
                    | "Runtime.evaluate"
                    | "Runtime.callFunctionOn"
                    | "Runtime.getProperties"
                    | "Runtime.awaitPromise"
                    | "Runtime.releaseObject"
                    | "Runtime.releaseObjectGroup"
                    | "Network.getResponseBody"
                    | "DOM.getDocument"
                    | "DOM.describeNode"
                    | "DOM.resolveNode"
                    | "DOM.querySelector"
                    | "DOM.querySelectorAll"
            ) || method.starts_with("Input."))
            && !cmd["params"]["url"]
                .as_str()
                .is_some_and(|url| url.starts_with("chrome:") || url.starts_with("crowser:"))
    }
    pub(super) fn command(&mut self, v: V, replies: &Sender<hub::Answer>) {
        self.processed = true;
        let c = &mut self.controller;
        let count = c.evaluations.len();
        let messages = c.handle(v);
        let _ = replies.send(Ok((messages, false, c.evaluations.len() == count)));
    }
    pub(super) fn poll(&mut self, replies: &Sender<hub::Answer>) {
        if !self.processed {
            return;
        }
        let c = &mut self.controller;
        if !c.evaluations.is_empty() {
            for tab in c.b.tabs.values_mut() {
                if let crate::page::Content::Live(page) = &mut tab.content {
                    page.poll_controller();
                }
            }
            for (_, reply) in c.ready_evaluations(None) {
                let _ = replies.send(Ok((vec![reply], false, true)));
            }
        }
    }
    pub(super) fn restore(self, owner: &mut Connection) {
        let c = self.controller;
        if self.processed {
            owner.evaluations.extend(c.evaluations);
            owner.object_frames.extend(c.object_frames);
            owner.object_worlds.extend(c.object_worlds);
            owner.loaders.extend(c.loaders);
            owner.responses.extend(c.responses);
            owner.worlds.extend(c.worlds);
            owner.scopes.unique.extend(c.scopes.unique);
        }
        owner.b.restore_tabs(c.b, self.processed);
    }
}
