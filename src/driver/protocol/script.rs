//! Convert remote values while they still belong to the addressed JS realm.
use super::{
    Browser, Connection, V, View, fault, flag, invalid, list, optional, string, uint, view,
};
use anyhow::Result;
use catpaw_engine::page::{InspectionResult, ScopeId};
use serde_json::json;
use std::time::{Duration, Instant};

pub(super) const MAPPER: &str = include_str!("../bidi_values.js");

pub(super) fn serialization(value: &V) -> Result<()> {
    if !value.is_object() {
        return Err(invalid("serializationOptions"));
    }
    for field in ["maxDomDepth", "maxObjectDepth"] {
        if let Some(depth) = value.get(field)
            && !depth.is_null()
        {
            uint(depth, field)?;
        }
    }
    if !matches!(
        optional(value, "includeShadowTree")?,
        None | Some("open" | "none" | "all")
    ) {
        return Err(invalid("includeShadowTree"));
    }
    Ok(())
}

// ECMAScript Date Time String Format is a syntax check. A valid
// expanded year can still produce an invalid Date after TimeClip.
fn date_string(s: &str) -> bool {
    static FORMAT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
           r"(?x)^(?:[0-9]{4}|[+-][0-9]{6})",
           r"(?:-(?:0[1-9]|1[0-2])(?:-(?:0[1-9]|[12][0-9]|3[01]))?)?",
           r"(?:T(?:(?:[01][0-9]|2[0-3]):[0-5][0-9](?::[0-5][0-9](?:[.][0-9]{3})?)?|24:00(?::00(?:[.]000)?)?)",
           r"(?:Z|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])?)?$"
        )).expect("valid date expression")
    });
    !s.starts_with("-000000") && FORMAT.is_match(s)
}

pub(super) fn local_value(v: &V) -> Result<()> {
    if !v.is_object() {
        return Err(invalid("argument"));
    }
    let handle = optional(v, "handle")?;
    let shared = optional(v, "sharedId")?;
    if handle.is_some() || shared.is_some() {
        return Ok(());
    }
    let value = &v["value"];
    match string(v, "type")? {
        "null" | "undefined" => {}
        "number"
            if value.is_number()
                || matches!(
                    value.as_str(),
                    Some("NaN" | "-0" | "Infinity" | "-Infinity")
                ) => {}
        "string" | "bigint" if value.is_string() => {}
        "date" if value.as_str().is_some_and(date_string) => {}
        "boolean" if value.is_boolean() => {}
        "regexp" => {
            string(value, "pattern")?;
            optional(value, "flags")?;
        }
        "channel" => {
            string(value, "channel")?;
            if !matches!(optional(value, "ownership")?, None | Some("root" | "none")) {
                return Err(invalid("ownership"));
            }
            if let Some(opts) = value.get("serializationOptions") {
                serialization(opts)?;
            }
        }
        "array" | "set" => {
            for item in list(v, "value")? {
                local_value(item)?;
            }
        }
        "object" | "map" => {
            for pair in list(v, "value")? {
                let Some([key, item]) = pair.as_array().map(Vec::as_slice) else {
                    return Err(invalid("mapping"));
                };
                if !key.is_string() {
                    local_value(key)?;
                }
                local_value(item)?;
            }
        }
        _ => return Err(invalid("local value")),
    }
    Ok(())
}

fn normalize(method: &str, params: &V) -> Result<(String, V)> {
    let mut opts = json!({"action":method,"arguments":[],"serializationOptions":{}});
    if method == "script.disown" {
        if !list(params, "handles")?.iter().all(V::is_string) {
            return Err(invalid("handles"));
        }
        opts["handles"] = params["handles"].clone();
        return Ok(("void 0".into(), opts));
    }
    opts["awaitPromise"] = params["awaitPromise"]
        .as_bool()
        .ok_or_else(|| invalid("awaitPromise"))?
        .into();
    let ownership = optional(params, "resultOwnership")?.unwrap_or("none");
    if !matches!(ownership, "none" | "root") {
        return Err(invalid("resultOwnership"));
    }
    opts["resultOwnership"] = ownership.into();
    if let Some(v) = params.get("serializationOptions") {
        serialization(v)?;
        opts["serializationOptions"] = v.clone();
    }
    flag(params, "userActivation", false)?;
    let src = if method == "script.callFunction" {
        if let Some(receiver) = params.get("this") {
            local_value(receiver)?;
            opts["this"] = receiver.clone();
        }
        if params.get("arguments").is_some() {
            for value in list(params, "arguments")? {
                local_value(value)?;
            }
            opts["arguments"] = params["arguments"].clone();
        }
        format!("({}\n)", string(params, "functionDeclaration")?)
    } else {
        string(params, "expression")?.to_owned()
    };
    Ok((src, opts))
}

fn unpack(raw: &str) -> Result<V> {
    let mut message: V = serde_json::from_str(raw)?;
    let Some(parts) = message.get_mut("parts").and_then(V::as_array_mut) else {
        return Ok(message);
    };
    let mut values: Vec<V> = Vec::with_capacity(parts.len());
    for part in parts {
        let mut take = |key: &V| -> Result<V> {
            let index = key
                .as_u64()
                .ok_or_else(|| fault("unknown error", "Missing part index"))?;
            values
                .get_mut(index as usize)
                .map(V::take)
                .ok_or_else(|| fault("unknown error", "Invalid part index"))
        };
        let result = match part[0].as_u64() {
            Some(0) => part[1].take(),
            Some(1) => V::Array(
                part[1]
                    .as_array()
                    .ok_or_else(|| invalid("array representation"))?
                    .iter()
                    .map(take)
                    .collect::<Result<_>>()?,
            ),
            Some(2) => {
                let mut entries = serde_json::Map::new();
                for entry in part[1]
                    .as_array()
                    .ok_or_else(|| invalid("object representation"))?
                {
                    let key = entry[0].as_str().ok_or_else(|| invalid("object key"))?;
                    entries.insert(key.to_owned(), take(&entry[1])?);
                }
                V::Object(entries)
            }
            _ => return Err(fault("unknown error", "Unknown result part")),
        };
        values.push(result);
    }
    values
        .pop()
        .ok_or_else(|| fault("unknown error", "Empty result"))
}

pub(super) struct Pending {
    task: catpaw_engine::page::Inspection,
    view: View,
}
impl Connection {
    pub(super) fn poll_scripts(&mut self, b: &mut Browser) {
        for (id, job) in std::mem::take(&mut self.waiting) {
            let result = b
                .tabs
                .get_mut(&job.view.tab)
                .and_then(|t| t.live().ok())
                .map_or_else(
                    || Some(Err("Context destroyed".to_owned())),
                    |page| job.task.poll(page),
                );
            if let Some(result) = result {
                let result = result
                    .map_err(crate::page::script_error)
                    .and_then(|s| self.finish_script(b, &job.view, &s));
                self.events.push(super::response(&id, result));
            } else {
                self.waiting.push((id, job));
            }
        }
    }
    pub(super) fn run_script(
        &mut self,
        b: &mut Browser,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let (src, mut options) = normalize(method, p)?;
        let target = &p["target"];
        let mut sandbox = optional(target, "sandbox")?
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let v = match (optional(target, "context")?, optional(target, "realm")?) {
            (Some(id), _) => view(views, id)?,
            (None, Some(key)) => if let Some((owner, named)) = self.sandboxes.get(key) {
                sandbox = Some(named.clone());
                views.iter().find(|v| &v.realm() == owner)
            } else {
                views.iter().find(|v| v.realm() == key)
            }
            .ok_or_else(|| fault("no such frame", "Unknown realm"))?,
            _ => return Err(invalid("target")),
        };
        v.select(b)?;
        let realm = if let Some(name) = &sandbox {
            let root = v.realm();
            if let Some((id, _)) = self
                .sandboxes
                .iter()
                .find(|(_, entry)| entry.0 == root && &entry.1 == name)
            {
                id.clone()
            } else {
                let id = b.id("sandbox-");
                self.sandboxes.insert(id.clone(), (root, name.clone()));
                let mut info = v.realm_info();
                info["sandbox"] = name.clone().into();
                info["realm"] = id.clone().into();
                self.emit("script.realmCreated", v, info);
                id
            }
        } else {
            v.realm()
        };
        options["realm"] = realm.clone().into();
        options["context"] = v.id.clone().into();
        options["topWindow"] = v.tab.clone().into();
        options["parentWindow"] = json!(v.parent);
        let id = b.id("remote-");
        let encoded = options.to_string();
        let tab = b.tab_mut()?;
        let mut limits = tab.options.limits.clone();
        let deadline = Instant::now() + limits.wall.min(Duration::from_secs(30));
        limits.virtual_ms = limits.virtual_ms.max(50.0);
        let page = tab.live()?;
        let scope = ScopeId::Frame(v.frame);
        if let Some(state) = page.frame_state(v.frame) {
            if p["userActivation"] == true {
                state.note_user_activation();
            }
            let active = state.has_transient_activation();
            let _ = page.eval(&format!(
                r#"(()=>{{
                if (!('maxTouchPoints' in navigator))
                    Reflect.defineProperty(navigator,'maxTouchPoints',{{configurable:true,value:0}});
                if (window.screen && !('orientation' in screen)) {{
                    Reflect.defineProperty(screen,'orientation',{{configurable:true,get() {{
                        const orientation=new EventTarget();
                        Object.defineProperties(orientation,{{
                            type:{{configurable:true,value:screen.width>=screen.height?'landscape-primary':'portrait-primary'}},
                            angle:{{configurable:true,value:0}}
                        }});
                        Reflect.defineProperty(screen,'orientation',{{configurable:true,value:orientation}});
                        return orientation;
                    }}}});
                }}
                const prior=navigator.userActivation;
                if(!prior || Object.hasOwn(navigator,'userActivation')) {{
                    const hasBeenActive={active} || !!prior?.hasBeenActive;
                    Reflect.defineProperty(navigator,'userActivation',{{configurable:true,
                        value:Object.freeze({{isActive:{active},hasBeenActive}})}});
                }}
            }})()"#
            ));
        }
        let track_history = self.subscriptions.values().any(|s| {
            s.events.contains("browsingContext.historyUpdated")
                || s.events.contains("browsingContext.fragmentNavigated")
        });
        if track_history {
            let _ = page.eval(&format!("({})()", include_str!("history.js")));
        }
        boa_engine::Script::register_host_expression(Some("crowser:inspector"), MAPPER);
        if let Some(name) = &sandbox {
            page.select_inspector_world(Some(&format!("bidi:{name}")))
                .map_err(crate::page::script_error)?;
            let locale = self.settings.get(v, "locale");
            let zone = self.settings.get(v, "timezone");
            let prior = self.sandbox_intl.get(&realm);
            if prior.map_or(!locale.is_null() || !zone.is_null(), |(l, z)| {
                l != locale || z != zone
            }) {
                let source = format!("({})({locale},{zone},true);''", include_str!("locale.js"));
                let update = page.begin_scope_inspection(
                    scope,
                    &source,
                    "crowser:emulation",
                    "()=>''",
                    None,
                    &limits,
                    Some(limits.wall),
                    false,
                );
                if let Err(e) = update {
                    let _ = page.select_inspector_world(None);
                    return Err(crate::page::script_error(e));
                }
                self.sandbox_intl
                    .insert(realm.clone(), (locale.clone(), zone.clone()));
            }
        }
        let result = page.begin_scope_inspection(
            scope,
            &src,
            &v.url,
            MAPPER,
            Some((&id, &encoded)),
            &limits,
            Some(limits.wall),
            false,
        );
        if sandbox.is_some() {
            page.select_inspector_world(None)
                .map_err(crate::page::script_error)?;
        }
        let raw = match result {
            Ok(InspectionResult::Ready(text)) => text,
            Ok(InspectionResult::Pending(task)) => {
                let mut left = limits.max_steps;
                loop {
                    if let Some(out) = task.poll(page) {
                        break out.map_err(crate::page::script_error)?;
                    }
                    if self.bluetooth_events(page, v)? || !page.intercepted_requests().is_empty() {
                        self.pending_script = Some(Pending {
                            task,
                            view: v.clone(),
                        });
                        return Ok(V::Null);
                    }
                    if left == 0 || Instant::now() >= deadline {
                        return Err(fault("timeout", "Script promise did not settle"));
                    }
                    limits.wall = deadline.saturating_duration_since(Instant::now());
                    limits.max_steps = left;
                    let report = page.settle(&limits);
                    left = left.saturating_sub(report.steps.max(1));
                    if report.steps == 0 {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
            }
            Ok(InspectionResult::Primitive(_)) => {
                return Err(fault("unknown error", "Expected a mapped result"));
            }
            Err(message) => {
                return Ok(json!({"type":"exception","realm":realm,"exceptionDetails":{
                    "text":message,"exception":{"type":"error"},"lineNumber":0,"columnNumber":0,
                    "stackTrace":{"callFrames":[]}
                }}));
            }
        };
        if track_history
            && let Ok(raw) = page.eval("window[Symbol.for('crowser.webdriver.historyChanges')]()")
            && let Ok(changes) = serde_json::from_str::<Vec<V>>(&raw)
        {
            for change in changes {
                if let Some(url) = change["url"].as_str() {
                    self.history_change(v, url, change["fragment"] == true);
                }
            }
        }
        self.bluetooth_events(page, v)?;
        page.follow_navigations()
            .map_err(crate::page::script_error)?;
        tab.url = page.url();
        self.finish_script(b, v, &raw)
    }

    fn finish_script(&mut self, b: &Browser, v: &View, raw: &str) -> Result<V> {
        let mut envelope = unpack(raw)?;
        if let Some(tab) = b.tabs.get(&v.tab)
            && let crate::page::Content::Live(page) = &tab.content
            && let Some(state) = page.frame_state(v.frame)
        {
            resolve_windows(&mut envelope, &v.tab, state);
        }
        // Disown also drains queued channel messages but has an empty result.
        let realm = envelope["out"]
            .get("realm")
            .cloned()
            .unwrap_or_else(|| v.realm().into());
        if let Some(e) = envelope.get("failure") {
            let kind = match e["error"].as_str() {
                Some("no such node") => "no such node",
                Some("no such handle") => "no such handle",
                Some("unsupported operation") => "unsupported operation",
                Some("unknown error") => "unknown error",
                _ => "invalid argument",
            };
            return Err(fault(
                kind,
                e["message"].as_str().unwrap_or("Value conversion failed"),
            ));
        }
        if let Some(messages) = envelope["messages"].as_array() {
            for m in messages {
                self.emit(
                    "script.message",
                    v,
                    json!({"source":{"context":v.id,"realm":realm,"userContext":v.user},
                    "channel":m["channel"],"data":m["data"]}),
                );
            }
        }
        Ok(envelope["out"].take())
    }
}

/// Only the mapper emits numeric window indices. Author objects are
/// represented as arrays of key/value pairs and cannot impersonate them.
fn resolve_windows(value: &mut V, tab: &str, state: &catpaw_web::PageState) {
    match value {
        V::Object(obj) => {
            if obj.get("type").and_then(V::as_str) == Some("window")
                && let Some(ctx) = obj.get_mut("value").and_then(|v| v.get_mut("context"))
                && let Some(index) = ctx.as_u64().and_then(|i| i.checked_sub(1))
                && let Some(id) = state
                    .frames
                    .named_child(&state.dom.borrow(), &index.to_string())
            {
                *ctx = super::context_id(tab, id).into();
            }
            for field in obj.values_mut() {
                resolve_windows(field, tab, state);
            }
        }
        V::Array(items) => {
            for item in items {
                resolve_windows(item, tab, state);
            }
        }
        _ => {}
    }
}
