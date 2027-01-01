//! Keep controller scripts scoped to their selected top-level contexts or user contexts.
use super::script::{MAPPER, local_value};
use super::{
    Browser, Connection, V, View, fault, invalid, list, optional, string, strings, user, view,
};
use anyhow::Result;
use serde_json::json;
use std::collections::BTreeSet;
use std::sync::Arc;

pub(crate) struct Preload {
    id: String,
    source: String,
    args: V,
    pub(crate) sandbox: Option<String>,
    contexts: BTreeSet<String>,
    users: BTreeSet<String>,
}

impl Preload {
    pub(crate) fn applies(&self, tab: &str, group: &str) -> bool {
        (self.contexts.is_empty() || self.contexts.contains(tab))
            && (self.users.is_empty() || self.users.contains(group))
    }

    pub(crate) fn compile(&self, tab: &str) -> catpaw_engine::page::InspectorScript {
        let arguments = json!({"action":"script.callFunction","awaitPromise":false,"arguments":self.args,
            "context":tab,"preload":true,"serializationOptions":{}});
        catpaw_engine::page::InspectorScript {
            id: self.id.clone(),
            source: format!("({}\n)", self.source),
            arguments: arguments.to_string(),
        }
    }
}

pub(in crate::driver) fn initialize(b: &mut Browser) {
    b.config.observe_http = true;
    if b.config.inspector_start.is_none() {
        boa_engine::Script::register_host_expression(Some("crowser:inspector"), MAPPER);
        b.config.inspector_start = Some(Arc::new(catpaw_engine::page::InspectorStartup {
            mapper: MAPPER,
            scripts: Vec::new(),
        }));
    }
}

pub(super) fn add(b: &mut Browser, p: &V, views: &[View]) -> Result<V> {
    let source = string(p, "functionDeclaration")?.to_owned();
    let sandbox = optional(p, "sandbox")?
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut contexts = BTreeSet::new();
    let mut users = BTreeSet::new();
    if p.get("contexts").is_some() && p.get("userContexts").is_some() {
        return Err(invalid("script scope"));
    }
    if p.get("contexts").is_some() {
        for id in strings(p, "contexts")? {
            let target = view(views, &id)?;
            if target.parent.is_some() {
                return Err(invalid("non-top-level context"));
            }
            contexts.insert(id);
        }
    }
    if p.get("userContexts").is_some() {
        for name in strings(p, "userContexts")? {
            users.insert(user(b, &name)?.to_owned());
        }
    }
    let args = if p.get("arguments").is_some() {
        for value in list(p, "arguments")? {
            if value["type"] != "channel"
                || value.get("handle").is_some()
                || value.get("sharedId").is_some()
            {
                return Err(invalid("channel"));
            }
            local_value(value)?;
        }
        p["arguments"].clone()
    } else {
        json!([])
    };
    if b.bidi_preloads.len() >= 1024 {
        return Err(fault("unsupported operation", "Too many preload scripts"));
    }
    let id = b.id("preload-");
    b.bidi_preloads.push(Preload {
        id: id.clone(),
        source,
        args,
        sandbox,
        contexts,
        users,
    });
    Ok(json!({"script":id}))
}

pub(super) fn remove(b: &mut Browser, p: &V) -> Result<V> {
    let id = string(p, "script")?;
    let i = b
        .bidi_preloads
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| fault("no such script", "Unknown preload script"))?;
    b.bidi_preloads.remove(i);
    Ok(json!({}))
}

impl Connection {
    pub(super) fn dispatch_preloads(&mut self, b: &mut Browser, old: &[View], views: &[View]) {
        if b.bidi_preloads.is_empty() {
            return;
        }
        let active = b.current.clone();
        let active_frame = b
            .tab_mut()
            .and_then(|tab| tab.live())
            .map(|page| page.current_frame())
            .ok();
        for item in views {
            if old
                .iter()
                .any(|prior| prior.id == item.id && prior.epoch == item.epoch)
            {
                continue;
            }
            let Some(group) = b.groups.get(&item.tab) else {
                continue;
            };
            let mut pending = Vec::new();
            let mut drain = false;
            for init in b
                .bidi_preloads
                .iter()
                .filter(|s| s.applies(&item.tab, group))
            {
                if let Some(name) = &init.sandbox {
                    pending.push(json!({"target":{"context":item.id,"sandbox":name},"functionDeclaration":init.source,
                        "arguments":init.args,"awaitPromise":false}));
                } else if init.args.as_array().is_some_and(|a| !a.is_empty()) {
                    drain = true;
                }
            }
            if drain {
                let target = json!({"target":{"context":item.id},"handles":[]});
                let _ = self.run_script(b, "script.disown", &target, views);
            }
            for script in pending {
                let _ = self.run_script(b, "script.callFunction", &script, views);
            }
        }
        if !active.is_empty()
            && b.switch(&active).is_ok()
            && let Some(frame) = active_frame
            && let Ok(page) = b.tab_mut().and_then(|tab| tab.live())
        {
            let _ = page.select_inspector_frame(frame);
        }
    }
}
