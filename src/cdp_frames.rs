//! Resolve DOM handles, world IDs and viewport coordinates in their
//! owning browsing contexts. No document gets a reference to another
//! frame's JS heap through these inspector-only operations.
use super::*;
use catpaw_engine::FrameId;

#[derive(Default)]
pub(super) struct FrameScopes {
    next: u32,
    children: HashMap<(String, String), Vec<V>>,
    nodes: HashMap<u32, (String, FrameId, u64, catpaw_dom::NodeId)>,
    reverse: HashMap<(String, FrameId, u64, catpaw_dom::NodeId), u32>,
    pub(super) unique: HashMap<String, (String, FrameId, u64, usize)>,
    focus: HashMap<String, FrameId>,
}

impl Connection {
    fn publish_child(&mut self, child: &V, attach: bool, initial_inherited: bool) {
        let id = &child["id"];
        if attach {
            self.event(
                "Page.frameAttached",
                json!({"frameId":id,"parentFrameId":child["parentId"]}),
            );
        }
        self.event("Page.frameStartedLoading", json!({"frameId":id}));
        if !initial_inherited {
            self.event(
                "Page.frameNavigated",
                json!({"frame":child,"type":"Navigation"}),
            );
        }
        if self.runtimes.contains(&self.sid) {
            self.child_context(child, "", 1);
            let worlds = self.worlds.get(&self.sid).cloned().unwrap_or_default();
            for (index, world) in worlds.iter().enumerate() {
                self.child_context(child, world, index + 2);
            }
        }
        for name in [
            "init",
            "DOMContentLoaded",
            "load",
            "networkAlmostIdle",
            "networkIdle",
        ] {
            self.event("Page.lifecycleEvent",json!({"frameId":id,"loaderId":child["loaderId"],"name":name,"timestamp":self.timestamp()}));
        }
        self.event("Page.frameStoppedLoading", json!({"frameId":id}));
    }

    pub(super) fn remember_children(&mut self, frames: Vec<V>) {
        if frames.is_empty() {
            if !self.scopes.children.is_empty() {
                self.scopes
                    .children
                    .remove(&(self.b.current.clone(), self.sid.clone()));
            }
        } else {
            self.scopes
                .children
                .insert((self.b.current.clone(), self.sid.clone()), frames);
        }
    }

    fn destroy_contexts(&mut self, id: &str) {
        let Some(frame) = id.rsplit(':').next().and_then(|s| s.parse::<u32>().ok()) else {
            return;
        };
        let frame = FrameId(frame);
        if frame.0 == 0 {
            return;
        }
        if self.runtimes.contains(&self.sid) {
            let count = self.worlds.get(&self.sid).map_or(0, Vec::len) + 1;
            for world in 1..=count {
                self.event(
                    "Runtime.executionContextDestroyed",
                    json!({"executionContextId":frame.0 as usize*1000+world}),
                );
            }
        }
        self.scopes
            .nodes
            .retain(|_, (target, key, _, _)| target != &self.b.current || *key != frame);
        self.scopes
            .reverse
            .retain(|(target, key, _, _), _| target != &self.b.current || *key != frame);
        self.scopes
            .unique
            .retain(|_, (target, key, _, _)| target != &self.b.current || *key != frame);
        if self.keyboard_scope() == frame {
            self.scopes.focus.remove(&self.b.current);
        }
    }

    /// Publish committed changes in tree order. Destroy each replaced
    /// execution context without invalidating the main document.
    pub(super) fn sync_children(&mut self) -> Result<()> {
        let active = self.children()?;
        // Keep the last detach observable even when the new tree is empty.
        if active.is_empty() && self.scopes.children.is_empty() {
            return Ok(());
        }
        let sid = self.sid.clone();
        let mut listeners = self.interested(&["page"]);
        if !listeners.contains(&sid) {
            listeners.push(sid.clone());
        }
        for listener in listeners {
            self.sid = listener;
            let key = (self.b.current.clone(), self.sid.clone());
            let old = self.scopes.children.remove(&key).unwrap_or_default();
            for prior in old.iter().rev() {
                if !active.iter().any(|child| child["id"] == prior["id"]) {
                    self.destroy_contexts(prior["id"].as_str().unwrap_or_default());
                    self.event(
                        "Page.frameDetached",
                        json!({"frameId":prior["id"],"reason":"remove"}),
                    );
                }
            }
            for child in &active {
                let prior = old.iter().find(|entry| entry["id"] == child["id"]);
                if prior.is_some_and(|v| v["loaderId"] == child["loaderId"]) {
                    if prior.is_some_and(|v| v["url"] != child["url"]) {
                        self.event("Page.navigatedWithinDocument",json!({"frameId":child["id"],"url":child["url"],"navigationType":"fragment"}));
                    }
                    continue;
                }
                if prior.is_some() {
                    self.destroy_contexts(child["id"].as_str().unwrap_or_default());
                }
                let inherited = prior.is_none()
                    && child["url"] == "about:blank"
                    && child["id"]
                        .as_str()
                        .and_then(|s| s.rsplit(':').next()?.parse::<u32>().ok())
                        .is_some_and(|n| self.initial_script_frame(FrameId(n)));
                self.publish_child(child, prior.is_none(), inherited);
            }
            self.remember_children(active.clone());
        }
        self.sid = sid;
        Ok(())
    }

    fn initial_script_frame(&self, id: FrameId) -> bool {
        let Ok(tab) = self.b.tab() else {
            return false;
        };
        let crate::page::Content::Live(page) = &tab.content else {
            return false;
        };
        let Some(child) = page.frames().into_iter().find(|f| f.id == id) else {
            return false;
        };
        let (Some(parent), Some(el)) = (child.parent, child.element) else {
            return false;
        };
        page.frame_state(parent).is_some_and(|p| {
            p.dom
                .borrow()
                .attr(el, "src")
                .and_then(|s| s.trim().split_once(':'))
                .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("javascript"))
        })
    }

    pub(super) fn navigate_child(&mut self, frame: &str, url: &str) -> Result<V> {
        let raw = frame
            .strip_prefix(&format!("{}:child:", self.b.current))
            .context("Unknown frame")?;
        let id = FrameId(raw.parse()?);
        let dest = url::Url::parse(url)?;
        ensure!(
            matches!(dest.scheme(), "http" | "https" | "data" | "about"),
            "Unsupported frame destination"
        );
        ensure!(
            self.children()?.iter().any(|v| v["id"] == frame),
            "Unknown frame"
        );
        let page = self.b.tab_mut()?.live()?;
        let before = page.document_epoch(id);
        page.goto_in(id, dest)?;
        let changed = before != page.document_epoch(id);
        self.sync_children()?;
        let frames = self.children()?;
        let child = frames
            .iter()
            .find(|f| f["id"] == frame)
            .context("Frame detached")?;
        if !changed && child["url"] != url {
            return Ok(json!({"frameId":frame,"errorText":"Frame navigation failed"}));
        }
        Ok(json!({"frameId":frame,"loaderId":child["loaderId"],"isDownload":false}))
    }

    pub(super) fn current_scope(&self) -> FrameId {
        if let Ok(tab) = self.b.tab()
            && let crate::page::Content::Live(page) = &tab.content
        {
            return page.current_frame();
        }
        FrameId(0)
    }

    pub(super) fn child_id(&self, id: FrameId) -> String {
        if id == self.b.root_frame() {
            self.b.current.clone()
        } else {
            format!("{}:child:{}", self.b.current, id.0)
        }
    }

    pub(super) fn bind_world(&mut self, unique: &str, id: FrameId, world: usize) {
        if let Ok(tab) = self.b.tab()
            && let crate::page::Content::Live(page) = &tab.content
            && let Some(epoch) = page.document_epoch(id)
        {
            self.scopes.unique.insert(
                unique.to_owned(),
                (self.b.current.clone(), id, epoch, world),
            );
        }
    }

    pub(super) fn reset_scopes(&mut self) {
        self.scopes
            .nodes
            .retain(|_, (target, _, _, _)| target != &self.b.current);
        self.scopes
            .reverse
            .retain(|(target, _, _, _), _| target != &self.b.current);
        self.scopes
            .unique
            .retain(|_, (target, _, _, _)| target != &self.b.current);
        self.scopes.focus.remove(&self.b.current);
    }

    pub(super) fn focus_scope(&mut self, id: FrameId) {
        self.scopes.focus.insert(self.b.current.clone(), id);
    }

    pub(super) fn keyboard_scope(&self) -> FrameId {
        if let Some(&id) = self.scopes.focus.get(&self.b.current)
            && let Ok(tab) = self.b.tab()
            && let crate::page::Content::Live(page) = &tab.content
            && page.frame_state(id).is_some()
        {
            return id;
        }
        self.current_scope()
    }

    pub(super) fn unique_frame(&self, key: &str) -> Result<u32> {
        let (target, id, epoch, _) = self
            .scopes
            .unique
            .get(key)
            .context("Cannot find context with specified id")?;
        ensure!(
            *target == self.b.current,
            "Execution context belongs to another page"
        );
        let crate::page::Content::Live(page) = &self.b.tab()?.content else {
            bail!("No live page")
        };
        ensure!(
            page.document_epoch(*id) == Some(*epoch),
            "Execution context was destroyed"
        );
        Ok(id.0)
    }

    pub(super) fn export_child_node(&mut self, frame: FrameId, index: usize) -> Result<usize> {
        if frame.0 == 0 {
            return Ok(index);
        }
        let target = self.b.current.clone();
        let page = self.b.tab_mut()?.live()?;
        let state = page.frame_state(frame).context("Detached frame")?;
        let d = state.dom.borrow();
        let node = d
            .traverse(d.document())
            .nth(index.checked_sub(1).context("Missing node id")?)
            .context("No node for index")?;
        let key = (target, frame, state.epoch, node);
        if let Some(id) = self.scopes.reverse.get(&key) {
            return Ok(*id as usize);
        }
        let id = i32::MAX as u32 - self.scopes.next;
        ensure!(id > 1_000_000_000, "Too many backend node identifiers");
        self.scopes.next += 1;
        self.scopes.nodes.insert(id, key.clone());
        self.scopes.reverse.insert(key, id);
        Ok(id as usize)
    }

    fn local_node_params(&mut self, p: &V) -> Result<(FrameId, V)> {
        let mut args = p.clone();
        let mut scope = FrameId(
            p["objectId"]
                .as_str()
                .and_then(|s| self.object_frames.get(s).copied())
                .unwrap_or(0),
        );
        for key in ["nodeId", "backendNodeId"] {
            let Some(id) = p[key].as_u64().and_then(|n| u32::try_from(n).ok()) else {
                continue;
            };
            let Some((target, owner, epoch, node)) = self.scopes.nodes.get(&id) else {
                continue;
            };
            ensure!(*target == self.b.current, "No node in the current target");
            let page = self.b.tab_mut()?.live()?;
            let state = page
                .frame_state(*owner)
                .filter(|s| s.epoch == *epoch)
                .context("Detached frame node")?;
            let dom = state.dom.borrow();
            let index = dom
                .traverse(dom.document())
                .position(|n| n == *node)
                .context("Node is detached")?
                + 1;
            args[key] = json!(index);
            scope = *owner;
        }
        Ok((scope, args))
    }

    pub(super) fn handle_dom(&mut self, m: &str, p: &V) -> Result<V> {
        let (frame, args) = self.local_node_params(p)?;
        if frame.0 != 0 {
            self.switch_frame(frame.0)?;
        }
        self.active_world = self.request_world(&args)?;
        let result = self.page_command(m, &args);
        self.active_world = 0;
        if frame.0 != 0 {
            let root = self.b.root_frame();
            self.b.tab_mut()?.live()?.select_inspector_frame(root)?;
        }
        let mut result = result?;
        if frame.0 != 0 {
            if let Some(n) = result["node"]["nodeId"].as_u64() {
                let id = self.export_child_node(frame, n as usize)?;
                result["node"]["nodeId"] = json!(id);
                result["node"]["backendNodeId"] = json!(id);
            }
            if let Some(n) = result["nodeId"].as_u64().filter(|&x| x != 0) {
                result["nodeId"] = json!(self.export_child_node(frame, n as usize)?);
            }
            if let Some(ids) = result.get_mut("nodeIds").and_then(V::as_array_mut) {
                for n in ids.iter_mut() {
                    if let Some(index) = n.as_u64() {
                        *n = json!(self.export_child_node(frame, index as usize)?);
                    }
                }
            }
        }
        Ok(result)
    }

    pub(super) fn owner_node(&mut self, child: &str) -> Result<V> {
        let suffix = child
            .strip_prefix(&format!("{}:child:", self.b.current))
            .context("Wrong parent target")?;
        let frame = FrameId(suffix.parse()?);
        let page = self.b.tab_mut()?.live()?;
        let f = page
            .frames()
            .into_iter()
            .find(|f| f.id == frame)
            .context("No frame")?;
        let element = f.element.context("Not an embedded frame")?;
        let owner = f.parent.context("Frame without a parent")?;
        let index = {
            let state = page.frame_state(owner).context("No parent")?;
            let dom = state.dom.borrow();
            dom.traverse(dom.document())
                .position(|el| el == element)
                .context("Frame owner disappeared")?
                + 1
        };
        let index = self.export_child_node(owner, index)?;
        Ok(json!({"nodeId":index,"backendNodeId":index}))
    }

    pub(super) fn point_frame(&mut self, mut x: f32, mut y: f32) -> Result<(FrameId, f32, f32)> {
        let page = self.b.tab_mut()?.live()?;
        let mut frame = page.current_frame();
        while let Some(state) = page.frame_state(frame) {
            let Some(el) = agent::element_at(state, x, y) else {
                break;
            };
            let Some(child) = state
                .frames
                .child_of(el)
                .filter(|n| page.frame_state(*n).is_some())
            else {
                break;
            };
            let Some((left, top, w, h)) = agent::frame_content_box(state, el) else {
                break;
            };
            if x < left || x >= left + w || y < top || y >= top + h {
                break;
            }
            x -= left;
            y -= top;
            frame = child;
        }
        Ok((frame, x, y))
    }

    pub(super) fn scroll_owner_chain(&mut self, index: usize) -> Result<()> {
        let page = self.b.tab_mut()?.live()?;
        let mut frame = page.current_frame();
        let mut element = {
            let state = page.frame_state(frame).context("No frame")?;
            let dom = state.dom.borrow();
            dom.traverse(dom.document())
                .nth(index.checked_sub(1).context("No node")?)
                .context("Detached element")?
        };
        loop {
            page.input_in(frame, |cx| {
                agent::scroll_for_inspector(cx, element);
                Ok(())
            })?;
            if frame.0 == 0 {
                break;
            }
            let frames = page.frames();
            let entry = frames
                .iter()
                .find(|f| f.id == frame)
                .context("Frame closed")?;
            let (Some(parent), Some(owner)) = (entry.parent, entry.element) else {
                break;
            };
            frame = parent;
            element = owner;
        }
        Ok(())
    }

    pub(super) fn frame_origin(&self, mut id: FrameId) -> Result<(f64, f64)> {
        if id.0 == 0 {
            return Ok((0., 0.));
        }
        let crate::page::Content::Live(page) = &self.b.tab()?.content else {
            bail!("No page")
        };
        let frames = page.frames();
        let mut pos = (0., 0.);
        while id.0 != 0 {
            let f = frames
                .iter()
                .find(|f| f.id == id)
                .context("Detached frame")?;
            let Some(el) = f.element else {
                break;
            };
            let parent = f.parent.context("No parent frame")?;
            let parent_state = page.frame_state(parent).context("No active frame")?;
            let (x, y, _, _) =
                agent::frame_content_box(parent_state, el).context("Frame has no layout box")?;
            pos.0 += f64::from(x);
            pos.1 += f64::from(y);
            id = parent;
        }
        Ok(pos)
    }
}
