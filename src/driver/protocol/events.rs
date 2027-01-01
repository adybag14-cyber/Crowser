//! Events sourced from the engine's per-frame console, history and dialogs.
use super::*;
use catpaw_engine::page::ScopeId;

pub(super) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Connection {
    pub(super) fn history_change(&mut self, v: &View, url: &str, fragment: bool) {
        self.recorded_history.insert(v.id.clone());
        let mut params = json!({"context":v.id,"userContext":v.user,"timestamp":now(),"url":url});
        if fragment {
            self.history_serial += 1;
            params["navigation"] = format!("fragment-{}", self.history_serial).into();
            self.emit("browsingContext.fragmentNavigated", v, params);
        } else {
            self.emit("browsingContext.historyUpdated", v, params);
        }
    }
    pub(super) fn history_events(&mut self, old: &[View], new: &[View]) {
        for v in new {
            if !self.recorded_history.contains(&v.id)
                && let Some(before) = old
                    .iter()
                    .find(|o| o.id == v.id && o.epoch == v.epoch && o.url != v.url)
            {
                self.history_change(
                    v,
                    &v.url,
                    before.url.split('#').next() == v.url.split('#').next(),
                );
            }
        }
    }
    pub(super) fn page_events(&mut self, b: &mut Browser, views: &[View], behavior: &V) {
        self.prompts
            .retain(|k, epoch| views.iter().any(|v| v.id == *k && v.epoch == *epoch));
        for v in views {
            let Some(tab) = b.tabs.get_mut(&v.tab) else {
                continue;
            };
            let file_limits = self
                .subscriptions
                .values()
                .any(|s| s.events.contains("input.fileDialogOpened"))
                .then(|| tab.options.limits.clone());
            let Ok(page) = tab.live() else { continue };
            let Some(state) = page.frame_state(v.frame).cloned() else {
                continue;
            };
            let policy = self
                .preferences
                .get(&v.user)
                .and_then(|opts| opts.get("unhandledPromptBehavior"))
                .unwrap_or(behavior);
            let handler = |kind: &str| {
                let action = super::super::prompt_action(policy, kind);
                action.strip_suffix(" and notify").unwrap_or(action)
            };
            // Keep ignored prompts in the engine until either transport
            // answers them. A later command must not repeat the open event.
            let dialog = state.dialogs.borrow().last().cloned();
            if dialog.is_none() {
                self.prompts.remove(&v.id);
            }
            let file = state
                .file_request
                .take()
                .map(|node| (node, handler("file").to_owned()));

            if let Some(d) = dialog
                && !self.prompts.contains_key(&v.id)
            {
                let action = handler(d.kind).to_owned();
                let mut opened = json!({"context":v.id,"userContext":v.user,"type":d.kind,"handler":action,"message":d.message});
                if d.kind == "prompt" {
                    opened["defaultValue"] = json!("");
                }
                self.emit("browsingContext.userPromptOpened", v, opened);
                if action == "ignore" {
                    self.prompts.insert(v.id.clone(), v.epoch);
                } else {
                    state.dialogs.borrow_mut().pop();
                    self.emit("browsingContext.userPromptClosed",v,json!({"context":v.id,"userContext":v.user,"type":d.kind,"accepted":action=="accept"}));
                }
            }
            if let (Some((id, file_handler)), Some(limits)) = (file, file_limits) {
                let multiple = state.dom.borrow().attr(id, "multiple").is_some();
                let mut event = json!({"context":v.id,"userContext":v.user,"multiple":multiple,"handler":file_handler});
                // Use the same realm-local reference table as script.evaluate
                // so the event's element is usable by input.setFiles.
                let index = {
                    let dom = state.dom.borrow();
                    dom.descendants(dom.document())
                        .filter(|&node| dom.is_html_element(node, "input"))
                        .position(|node| node == id)
                };
                if let Some(index) = index {
                    let opts = json!({"context":v.id,"realm":v.realm(),"serializationOptions":{}})
                        .to_string();
                    let source = format!("document.getElementsByTagName('input')[{index}]");
                    if let Ok(catpaw_engine::page::InspectionResult::Ready(raw)) = page
                        .begin_scope_inspection(
                            ScopeId::Frame(v.frame),
                            &source,
                            &v.url,
                            script::MAPPER,
                            Some((&v.realm(), &opts)),
                            &limits,
                            Some(limits.wall),
                            false,
                        )
                        && let Ok(message) = serde_json::from_str::<V>(&raw)
                        && let Some(shared) = message["out"]["result"]["sharedId"].as_str()
                    {
                        event["element"] = json!({"sharedId":shared});
                    }
                }
                self.emit("input.fileDialogOpened", v, event);
            }
            if state.console_len() == 0
                || !self.subscriptions.values().any(|s| {
                    s.events.contains("log.entryAdded")
                        && (s.users.is_empty() || s.users.contains(&v.user))
                        && (s.contexts.is_empty() || s.contexts.contains(&v.tab))
                })
            {
                continue;
            }
            let opts=json!({"context":v.id,"realm":v.realm(),"serializationOptions":{"maxObjectDepth":null}}).to_string();
            let mapper = format!(
                "(value,key,thrown)=>({})(value,thrown,'',key,{})",
                script::MAPPER,
                json!(opts)
            );
            for (msg, encoded, thrown) in
                page.take_console_for(ScopeId::Frame(v.frame), &mapper, &v.realm())
            {
                let method = msg.level.as_str();
                let level = if method == "log" { "info" } else { method };
                let mut entry = json!({"source":{"realm":v.realm(),"context":v.id,"userContext":v.user},"level":level,"text":msg.text,"timestamp":now()});
                if thrown {
                    entry["type"] = "javascript".into();
                    // The engine formats an uncaught exception with a stack.
                    // BiDi exposes the exception string and frames separately.
                    if let Some(message) = msg.text.strip_prefix("Uncaught ") {
                        entry["text"] = message.split("\n    at ").next().unwrap_or(message).into();
                    }
                    if let Some(raw) = encoded
                        && let Ok(result) = serde_json::from_str::<V>(&raw)
                        && let Some(details) = result["out"]["exceptionDetails"].as_object()
                    {
                        if let Some(text) = details.get("text") {
                            entry["text"] = text.clone();
                        }
                        if let Some(trace) = details.get("stackTrace") {
                            entry["stackTrace"] = trace.clone();
                        }
                    }
                } else {
                    entry["type"] = "console".into();
                    entry["method"] = method.into();
                    entry["args"] = encoded
                        .and_then(|s| serde_json::from_str::<V>(&s).ok())
                        .and_then(|mut m| {
                            m["out"]["result"]["value"]
                                .as_array_mut()
                                .map(std::mem::take)
                        })
                        .map_or_else(|| json!([{"type":"string","value":msg.text}]), V::Array);
                }
                if method == "log"
                    && let Some([arg]) = entry["args"].as_array().map(Vec::as_slice)
                    && let Some(label) = match arg["type"].as_str() {
                        Some("array") => Some("Array"),
                        Some("object") => Some("Object"),
                        Some("set") => Some("Set"),
                        Some("map") => Some("Map"),
                        _ => None,
                    }
                    && let Some(items) = arg["value"].as_array()
                {
                    entry["text"] = format!("{label}({})", items.len()).into();
                }
                self.emit("log.entryAdded", v, entry);
            }
        }
    }
    pub(super) fn handle_prompt(&mut self, b: &mut Browser, v: &View, p: &V) -> Result<V> {
        let accept = flag(p, "accept", true)?;
        let text = optional(p, "userText")?;
        self.prompts.remove(&v.id);
        let dialog = b
            .tabs
            .get_mut(&v.tab)
            .and_then(|tab| tab.live().ok())
            .and_then(|page| page.frame_state(v.frame).cloned())
            .and_then(|state| state.dialogs.borrow_mut().pop())
            .ok_or_else(|| fault("no such alert", "No open dialog"))?;
        let kind = dialog.kind;
        let mut event = json!({"context":v.id,"userContext":v.user,"accepted":accept,"type":kind});
        if accept && kind == "prompt" {
            let current = match &dialog.answer {
                catpaw_engine::DialogAnswer::Text(s) => s.as_str(),
                _ => "",
            };
            event["userText"] = text.unwrap_or(current).into();
        }
        self.emit("browsingContext.userPromptClosed", v, event);
        Ok(json!({}))
    }
}

pub(super) fn start_screencast(p: &V, top: bool) -> Result<V> {
    if !top {
        return Err(invalid("top-level context"));
    }
    optional(p, "mimeType")?;
    if let Some(dir) = optional(p, "destinationFolder")?
        && !std::path::Path::new(dir).is_dir()
    {
        return Err(invalid("destinationFolder"));
    }
    if let Some(video) = p.get("video") {
        if !video.is_object() {
            return Err(invalid("video"));
        }
        for k in ["width", "height", "frameRate"] {
            if let Some(n) = video.get(k) {
                uint(n, k)?;
            }
        }
    }
    flag(p, "audio", false)?;
    Err(fault("unsupported operation", "No video encoder available"))
}

pub(super) fn extension(method: &str, p: &V) -> Result<V> {
    if method == "webExtension.uninstall" {
        string(p, "extension")?;
        return Err(fault("no such web extension", "Unknown extension"));
    }
    let data = &p["extensionData"];
    match string(data, "type")? {
        "base64" => {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let archive = STANDARD
                .decode(string(data, "value")?)
                .map_err(|_| fault("unknown error", "Invalid base64 encoding"))?;
            if !archive.starts_with(b"PK\x03\x04") {
                return Err(fault("invalid web extension", "Invalid extension archive"));
            }
        }
        "path" | "archivePath" => {
            let path = std::path::Path::new(string(data, "path")?);
            if !path.is_absolute() || !path.exists() {
                return Err(fault("unknown error", "Extension path unavailable"));
            }
            if data["type"] == "path" && !path.join("manifest.json").is_file()
                || data["type"] == "archivePath" && !path.is_file()
            {
                return Err(fault("invalid web extension", "Invalid extension path"));
            }
        }
        _ => return Err(invalid("extensionData")),
    }
    Err(fault(
        "unsupported operation",
        "Web extensions are unavailable",
    ))
}
