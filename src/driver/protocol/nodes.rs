//! Resolve remote node references in their owning realm, including start nodes.
use super::*;
use std::{io::Read, path::Path};

impl Connection {
    pub(super) fn locate(
        &mut self,
        b: &mut Browser,
        p: &V,
        item: &View,
        views: &[View],
    ) -> Result<V> {
        let locator = &p["locator"];
        let count = p
            .get("maxNodeCount")
            .map(|n| uint(n, "maxNodeCount"))
            .transpose()?
            .unwrap_or(MAX_SAFE);
        if count == 0 {
            return Err(invalid("maxNodeCount"));
        }
        let mut opts = p
            .get("serializationOptions")
            .cloned()
            .unwrap_or_else(|| json!({}));
        script::serialization(&opts)?;
        // The containing list isn't part of the requested serialization depth.
        opts["maxObjectDepth"] = V::Null;
        let mut options = json!({"maxNodeCount":count,"locator":locator});
        let bad = || fault("invalid selector", "Invalid locator");
        match string(locator, "type")? {
            "css" => {
                let s = string(locator, "value")?;
                if catpaw_style::Selectors::parse(s).is_none() {
                    return Err(bad());
                }
            }
            "xpath" => {
                let s = string(locator, "value")?;
                if s.trim().is_empty() {
                    return Err(bad());
                }
                if s.contains(':') && !s.contains("::") && !s.contains(['"', '\'']) {
                    return Err(fault("unknown error", "Unresolved XPath namespace"));
                }
            }
            "innerText" => {
                if string(locator, "value")?.is_empty() {
                    return Err(bad());
                }
                flag(locator, "ignoreCase", false)?;
                if !matches!(
                    optional(locator, "matchType")?,
                    None | Some("full" | "partial")
                ) {
                    return Err(invalid("matchType"));
                }
                if let Some(n) = locator.get("maxDepth") {
                    uint(n, "maxDepth")?;
                }
            }
            "accessibility" => {
                let value = &locator["value"];
                if !value.is_object() {
                    return Err(invalid("accessibility"));
                }
                let name = optional(value, "name")?;
                let role = optional(value, "role")?;
                if name.is_none() && role.is_none() {
                    return Err(bad());
                }
                let state = b
                    .tab_mut()?
                    .live()?
                    .frame_state(item.frame)
                    .ok_or_else(|| no_context(&item.id))?;
                options["matches"] = json!(crate::driver::computed::matches_in_document(
                    state, role, name
                ));
            }
            "context" => {
                let target = view(views, string(&locator["value"], "context")?)?;
                let index = views
                    .iter()
                    .filter(|v| v.parent.as_ref() == Some(&item.id))
                    .position(|v| v.id == target.id)
                    .ok_or_else(|| invalid("child context"))?;
                options["frame"] = index.into();
                // A shadow-tree embedder need not have an indexed Window
                // property. Resolve the actual embedder in the parent DOM,
                // crossing each shadow boundary explicitly. Never descend
                // into the child realm to locate its owner.
                let page = b.tab_mut()?.live()?;
                if let Some(element) = page
                    .frames()
                    .iter()
                    .find(|f| f.id == target.frame)
                    .and_then(|f| f.element)
                    && let Some(state) = page.frame_state(item.frame)
                {
                    let dom = state.dom.borrow();
                    let mut node = element;
                    let mut path = Vec::new();
                    while node != dom.document() {
                        if let Some(parent) = dom.parent(node) {
                            let Some(i) = dom.children(parent).position(|c| c == node) else {
                                break;
                            };
                            path.push(Some(i));
                            node = parent;
                        } else if let Some(host) = dom.shadow_host(node) {
                            path.push(None);
                            node = host;
                        } else {
                            break;
                        }
                    }
                    if node == dom.document() {
                        path.reverse();
                        options["ownerPath"] = json!(path);
                    }
                }
            }
            _ => return Err(invalid("locator type")),
        }
        let mut args = vec![json!({"type":"string","value":options.to_string()})];
        if p.get("startNodes").is_some() {
            let roots = list(p, "startNodes")?;
            if roots.is_empty() {
                return Err(invalid("startNodes"));
            }
            for root in roots {
                let id = string(root, "sharedId")?;
                optional(root, "handle")?;
                args.push(json!({"sharedId":id}));
            }
        }
        let mut answer = self.run_script(
            b,
            "script.callFunction",
            &json!({"target":{"context":item.id},
            "awaitPromise":false,"functionDeclaration":include_str!("locate.js"),
            "arguments":args,"serializationOptions":opts}),
            views,
        )?;
        if answer["result"]["value"] == "invalid argument" {
            return Err(invalid("startNodes"));
        }
        if !answer["result"]["value"].is_array() {
            return Err(bad());
        }
        Ok(json!({"nodes":answer["result"]["value"].take()}))
    }

    pub(super) fn set_files(&mut self, b: &mut Browser, p: &V, views: &[View]) -> Result<V> {
        let item = view(views, string(p, "context")?)?;
        let id = string(&p["element"], "sharedId")?;
        optional(&p["element"], "handle")?;
        let files = list(p, "files")?;
        if !files.iter().all(V::is_string) {
            return Err(invalid("files"));
        }
        let answer=self.run_script(b,"script.callFunction",&json!({"target":{"context":item.id},
            "awaitPromise":false,"arguments":[{"sharedId":id}],
            "functionDeclaration":"el => el.nodeType === 1 ? Array.prototype.indexOf.call(document.querySelectorAll('*'),el) : -1"}),views)?;
        let index = answer["result"]["value"]
            .as_u64()
            .ok_or_else(|| fault("no such element", "Expected an element"))?
            as usize;
        let unable = || {
            fault(
                "unable to set file input",
                "Invalid file input or file selection",
            )
        };
        let node = b
            .tab()?
            .with_frame_dom(|d| {
                let n = d
                    .descendants(d.document())
                    .filter(|n| d.is_element(*n))
                    .nth(index)?;
                (d.is_html_element(n, "input")
                    && d.attr(n, "type")?.eq_ignore_ascii_case("file")
                    && d.attr(n, "disabled").is_none()
                    && !d.disabled_by_fieldset(n)
                    && (files.len() <= 1 || d.attr(n, "multiple").is_some()))
                .then_some(n)
            })
            .ok_or_else(unable)?;
        let selected = read_files(b, files)?;
        let page = b.tab_mut()?.live()?;
        page.input_in(item.frame, |cx| {
            catpaw_web::input::choose_files(cx, node, selected)
        })
        .map_err(|_| unable())?;
        Ok(json!({}))
    }
}

type Upload = (String, String, Vec<u8>);

pub(in crate::driver) fn read_files(b: &Browser, files: &[V]) -> Result<Vec<Upload>> {
    let unable = || {
        fault(
            "unable to set file input",
            "File unavailable or exceeds upload limit",
        )
    };
    if files.len() > 256 || (!files.is_empty() && !b.contexts[&b.group()].files) {
        return Err(unable());
    }
    let mut selected = Vec::new();
    let mut left = 32_000_000;
    for path in files {
        let path = Path::new(path.as_str().unwrap());
        if !path.is_absolute() || !path.is_file() {
            return Err(unable());
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(unable)?;
        let file = std::fs::File::open(path).map_err(|_| unable())?;
        if !file
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= left)
        {
            return Err(unable());
        }
        let mut data = Vec::new();
        file.take(left + 1)
            .read_to_end(&mut data)
            .map_err(|_| unable())?;
        left = left.checked_sub(data.len() as u64).ok_or_else(unable)?;
        let mime = match path.extension().and_then(|s| s.to_str()) {
            Some("txt") => "text/plain",
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            _ => "",
        };
        selected.push((name.to_owned(), mime.to_owned(), data));
    }
    Ok(selected)
}
