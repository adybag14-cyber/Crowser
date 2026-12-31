//! Stateful automation. A context shares cookies and local storage, while tabs
//! own separate documents, history, JS heaps and element references.
use crate::{
    job::Job,
    net::{self, Session},
    page::Tab,
    read::{self, first, tag},
};
use anyhow::{Context, Result, ensure};
use catpaw_dom::{Dom, NodeId};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct History {
    entries: Vec<String>,
    at: usize,
}

#[derive(Clone)]
pub(crate) struct Auxiliary {
    pub tab: String,
    pub frame: catpaw_engine::FrameId,
    pub opener: Option<String>,
    pub parent: String,
}

/// Settings which the controller may override for one target. Swapping
/// only these fields keeps the server's capabilities outside the page.
pub(crate) struct Overrides {
    width: u32,
    height: u32,
    scale: f32,
    dark: bool,
    print_media: bool,
    reduced_motion: bool,
    transparent: bool,
    javascript: bool,
    headers: BTreeMap<String, String>,
}
impl Overrides {
    pub(crate) fn for_job(job: &Job) -> Self {
        Self {
            width: job.width,
            height: job.height,
            scale: job.scale,
            dark: job.dark,
            print_media: job.print_media,
            reduced_motion: job.reduced_motion,
            transparent: job.transparent,
            javascript: job.javascript,
            headers: job.headers.clone(),
        }
    }
    pub(crate) fn swap(&mut self, job: &mut Job) {
        use std::mem::swap;
        swap(&mut self.width, &mut job.width);
        swap(&mut self.height, &mut job.height);
        swap(&mut self.scale, &mut job.scale);
        swap(&mut self.dark, &mut job.dark);
        swap(&mut self.print_media, &mut job.print_media);
        swap(&mut self.reduced_motion, &mut job.reduced_motion);
        swap(&mut self.transparent, &mut job.transparent);
        swap(&mut self.javascript, &mut job.javascript);
        swap(&mut self.headers, &mut job.headers);
    }
}

pub struct Browser {
    pub(crate) popups: BTreeMap<String, Auxiliary>,
    pub tabs: BTreeMap<String, Tab>,
    pub current: String,
    pub config: Job,
    pub(crate) bidi_preloads: Vec<crate::driver::Preload>,
    pub contexts: BTreeMap<String, Session>,
    pub groups: HashMap<String, String>,
    pub devices: HashMap<String, V>,
    pub(crate) overrides: HashMap<String, Overrides>,
    pub serial: u64,
    pub(crate) crashed: std::collections::HashSet<String>,
    history: HashMap<String, History>,
    refs: HashMap<String, (String, catpaw_engine::FrameId, NodeId)>,
    reverse: HashMap<(String, catpaw_engine::FrameId, NodeId), String>,
}
/// Dispose one document at a quiescent browser command boundary. A
/// replacement can share its GC thread with other open tabs, so retain
/// their roots and collect only after the old page has been dropped.
fn discard_tab(tab: Tab, closed: bool) {
    let large = tab.with_dom(|d| d.len() >= 4096);
    let live = matches!(&tab.content, crate::page::Content::Live(_));
    let occupied = large
        || (live
            && tab.url.scheme() != "about"
            && boa_engine::gc::managed_heap_bytes().0 >= 24 * 1024 * 1024);
    drop(tab);
    if live {
        // BoaPage::drop runs before the document fields release pending
        // observers, listeners and port callbacks. Drain those last handles
        // before tracing so they cannot retain a whole discarded realm.
        catpaw_engine::release_discarded_roots();
    }
    if occupied || closed {
        if live {
            boa_engine::gc::collect_after_discard();
        }
        #[cfg(target_os = "linux")]
        mimalloc::collect(true);
    }
}

impl Browser {
    pub fn new(private: bool, files: bool) -> Self {
        let default = Session {
            private,
            files,
            ..Default::default()
        };
        Self {
            tabs: BTreeMap::new(),
            popups: BTreeMap::new(),
            current: String::new(),
            config: Job::default(),
            bidi_preloads: Vec::new(),
            contexts: BTreeMap::from([(String::new(), default)]),
            groups: HashMap::new(),
            devices: HashMap::new(),
            overrides: HashMap::new(),
            serial: 0,
            crashed: Default::default(),
            history: HashMap::new(),
            refs: HashMap::new(),
            reverse: HashMap::new(),
        }
    }
    pub fn id(&mut self, prefix: &str) -> String {
        self.serial += 1;
        format!("{prefix}{}", self.serial)
    }
    pub fn context(&mut self) -> String {
        let key = self.id("context-");
        let s = &self.contexts[""];
        self.contexts.insert(
            key.clone(),
            Session {
                private: s.private,
                files: s.files,
                ..Default::default()
            },
        );
        key
    }
    pub fn group(&self) -> String {
        self.groups.get(&self.current).cloned().unwrap_or_default()
    }
    pub(crate) fn owner_id(&self) -> &str {
        self.popups
            .get(&self.current)
            .map_or(&self.current, |w| &w.tab)
    }
    pub(crate) fn root_frame(&self) -> catpaw_engine::FrameId {
        self.popups
            .get(&self.current)
            .map_or(catpaw_engine::FrameId(0), |w| w.frame)
    }

    pub fn tab(&self) -> Result<&Tab> {
        self.tabs
            .get(self.owner_id())
            .context("no_such_element: no active page")
    }
    pub fn tab_mut(&mut self) -> Result<&mut Tab> {
        let owner = self
            .popups
            .get(&self.current)
            .map_or(&self.current, |w| &w.tab);
        self.tabs
            .get_mut(owner)
            .context("no_such_element: no active page")
    }
    pub fn ensure_tab(&mut self) -> Result<()> {
        if self.tabs.is_empty() {
            self.create("about:blank", "")?;
        }
        Ok(())
    }
    pub fn sync(&mut self) {
        let g = self.group();
        if let Some(tab) = self.tabs.get(&self.current)
            && let Some(s) = self.contexts.get_mut(&g)
        {
            s.remember(tab)
        }
    }
    pub fn switch(&mut self, name: &str) -> Result<()> {
        ensure!(
            self.tabs.contains_key(name) || self.popups.contains_key(name),
            "no_such_element: unknown tab"
        );
        if name != self.current {
            let previous = self.owner_id().to_owned();
            self.sync();
            self.current = name.to_owned();
            if previous != self.owner_id()
                && !self.crashed.contains(name)
                && let Some(jar) = self.contexts[&self.group()].jar.clone()
            {
                let cookies = self.tab_mut()?.live()?.net().client().cookies();
                cookies.clear();
                cookies.load_json(&jar).map_err(anyhow::Error::msg)?;
            }
        }
        let root = self.root_frame();
        if self.config.observe_http
            && let Ok(page) = self.tab_mut()?.live()
        {
            page.select_inspector_frame(root)?;
        }
        Ok(())
    }
    pub fn create(&mut self, url: &str, group: &str) -> Result<String> {
        self.create_named(url, group, None)
    }

    /// A target advertised over HTTP keeps its ID in the browser protocol.
    pub(crate) fn create_named(
        &mut self,
        url: &str,
        group: &str,
        requested: Option<String>,
    ) -> Result<String> {
        ensure!(self.tabs.len() < 64, "busy: tab limit reached");
        ensure!(
            requested
                .as_ref()
                .is_none_or(|id| !id.is_empty() && !self.tabs.contains_key(id)),
            "bad_request: duplicate target ID"
        );
        ensure!(
            self.contexts.contains_key(group),
            "bad_request: unknown browser context"
        );
        self.sync();
        let previous = self.current.clone();
        self.current = requested.unwrap_or_else(|| self.id("tab-"));
        self.groups.insert(self.current.clone(), group.into());
        if let Err(err) = self.goto(url, None) {
            self.groups.remove(&self.current);
            self.current = previous;
            return Err(err);
        }
        Ok(self.current.clone())
    }
    /// Move the actual tab and its history, never clone or recreate the
    /// document. This is only used to keep unrelated tabs responsive while
    /// the owning controller is inside a synchronous modal callback.
    pub(crate) fn lend_tab(&mut self, name: &str, dest: &mut Browser) {
        if let Some(tab) = self.tabs.remove(name) {
            dest.tabs.insert(name.into(), tab);
        }
        if let Some(history) = self.history.remove(name) {
            dest.history.insert(name.into(), history);
        }
        if let Some(settings) = self.overrides.remove(name) {
            dest.overrides.insert(name.into(), settings);
        }
        if let Some(device) = self.devices.remove(name) {
            dest.devices.insert(name.into(), device);
        }
        if let Some(group) = self.groups.get(name) {
            dest.groups.insert(name.into(), group.clone());
            if let Some(ctx) = self.contexts.get(group) {
                dest.contexts
                    .entry(group.clone())
                    .or_insert_with(|| ctx.clone());
            }
        }
    }

    pub(crate) fn restore_tabs(&mut self, mut other: Browser, processed: bool) {
        if processed {
            other.sync();
            for id in other.tabs.keys() {
                self.invalidate(id)
            }
            // Commits in a different context must not overwrite the modal
            // page's unfinished document state.
            for (group, ctx) in other.contexts {
                if group != self.group() {
                    self.contexts.insert(group, ctx);
                }
            }
            self.serial = self.serial.max(other.serial);
        }
        self.tabs.append(&mut other.tabs);
        self.history.extend(other.history);
        self.devices.extend(other.devices);
        self.overrides.extend(other.overrides);
        self.groups.extend(other.groups);
        self.popups.append(&mut other.popups);
    }

    fn invalidate(&mut self, name: &str) {
        self.refs.retain(|_, (id, _, _)| id != name);
        self.reverse.retain(|(id, _, _), _| id != name)
    }
    /// Discard a renderer in response to an explicit controller command.
    /// Keep the tab and history so the same target can be reloaded.
    pub(crate) fn discard_renderer(&mut self) -> Result<()> {
        let id = self.current.clone();
        ensure!(
            self.tabs.contains_key(&id),
            "No independent renderer for this target"
        );
        self.sync();
        self.invalidate(&id);
        let tab = self.tab_mut()?;
        tab.content = crate::page::Content::Static(Box::default());
        tab.source = None;
        tab.pending_images.clear();
        self.crashed.insert(id);
        Ok(())
    }

    pub fn close(&mut self, name: &str) -> Result<()> {
        if name == self.current {
            self.sync()
        }
        if let Some(window) = self.popups.remove(name) {
            if let Some(tab) = self.tabs.get_mut(&window.tab)
                && let Ok(page) = tab.live()
                && page.is_popup(window.frame)
            {
                page.close_popup(window.frame)?;
            }
        } else {
            let old = self
                .tabs
                .remove(name)
                .context("no_such_element: unknown tab")?;
            discard_tab(old, true);
        }
        self.overrides.remove(name);
        self.crashed.remove(name);
        self.history.remove(name);
        self.groups.remove(name);
        self.devices.remove(name);
        self.invalidate(name);
        if name == self.current {
            self.current = self.tabs.keys().next().cloned().unwrap_or_default();
            if self.config.observe_http
                && let Ok(page) = self.tab_mut().and_then(Tab::live)
            {
                page.select_top_frame();
            }
        }
        Ok(())
    }
    pub fn goto(&mut self, url: &str, html: Option<String>) -> Result<()> {
        if self.config.observe_http
            && html.is_none()
            && self.popups.values().any(|p| p.tab == self.owner_id())
        {
            let root = self.root_frame();
            let parsed = url::Url::parse(url)?;
            ensure!(
                matches!(parsed.scheme(), "http" | "https" | "about" | "data"),
                "Unsupported document scheme"
            );
            let tab = self.tab_mut()?;
            let live = tab.live()?;
            live.goto_in(root, parsed)?;
            if root.0 == 0 {
                let new_url = live.url();
                let status = live.document().status;
                tab.url = new_url;
                tab.status = status;
                tab.source = None;
            }
        } else if self.popups.contains_key(&self.current) {
            let html = html.context("Popup markup required")?;
            self.tab_mut()?.eval(&format!(
                "document.open();document.write({});document.close();true",
                crate::page::quote(&html)
            ))?;
        } else {
            self.load(url, html)?;
        }
        self.visit(url);
        Ok(())
    }
    pub fn visit(&mut self, url: &str) {
        let h = self.history.entry(self.current.clone()).or_default();
        h.entries.truncate(h.at + 1);
        h.entries.push(url.into());
        if h.entries.len() > 50 {
            h.entries.remove(0);
        }
        h.at = h.entries.len() - 1;
    }
    fn local_history(&self) -> Option<std::cell::Ref<'_, catpaw_web::history::HistoryState>> {
        match &self.tab().ok()?.content {
            crate::page::Content::Live(page) => Some(page.state().document_history()),
            _ => None,
        }
    }

    pub fn navigation_history(&self) -> V {
        let Some(h) = self.history.get(&self.current) else {
            return json!({"currentIndex":0,"entries":[]});
        };
        let mut entries = h.entries.clone();
        let mut current = h.at;
        if let Some(local) = self.local_history()
            && !local.entries.is_empty()
        {
            current += local.index;
            entries.splice(h.at..=h.at, local.entries.iter().map(|e| e.url.to_string()));
        }
        let title = self.tab().map(|t| t.title()).unwrap_or_default();
        json!({"currentIndex":current,"entries":entries.iter().enumerate().map(|(i,url)|json!({"id":i+1,"url":url,"userTypedURL":url,"title":if i==current{title.as_str()}else{""},"transitionType":"link"})).collect::<Vec<_>>()})
    }

    /// Return true for traversal inside the same live document. Such a
    /// navigation preserves the JS heap and dispatches real popstate events.
    pub fn move_to(&mut self, entry: usize) -> Result<bool> {
        let h = self.history.get(&self.current).context("no history")?;
        let start = h.at;
        let (local_index, count) = self
            .local_history()
            .map_or((0, 1), |state| (state.index, state.entries.len().max(1)));
        if (start..start + count).contains(&entry) {
            let delta = entry as i64 - start as i64 - local_index as i64;
            if delta != 0 {
                let tab = self.tab_mut()?;
                let page = tab.live()?;
                page.traverse_history(i32::try_from(delta)?)?;
                tab.url = page.url();
            }
            return Ok(true);
        }
        let index = if entry < start {
            entry
        } else {
            entry - (count - 1)
        };
        ensure!(index < h.entries.len(), "unknown entry");
        self.travel(index as isize - start as isize)?;
        Ok(false)
    }

    pub fn in_document(&self, entry: usize) -> bool {
        self.history.get(&self.current).is_some_and(|h| {
            (h.at..h.at + self.local_history().map_or(1, |v| v.entries.len().max(1)))
                .contains(&entry)
        })
    }

    fn load(&mut self, url: &str, html: Option<String>) -> Result<()> {
        ensure!(!self.current.is_empty(), "no_such_element: no active tab");
        self.sync();
        let group = self.group();
        let device = self.devices.get(&self.current).cloned().unwrap_or(V::Null);
        let j = Job {
            url: url.to_owned(),
            html,
            user_agent: device["userAgent"]
                .as_str()
                .unwrap_or(&self.config.user_agent)
                .to_owned(),
            language: device["acceptLanguage"]
                .as_str()
                .unwrap_or(&self.config.language)
                .to_owned(),
            emulation: device,
            inspector_start: self.config.inspector_start.as_ref().map(|base| {
                let scripts = self
                    .bidi_preloads
                    .iter()
                    .filter(|script| {
                        script.sandbox.is_none() && script.applies(&self.current, &group)
                    })
                    .map(|script| script.compile(&self.current))
                    .collect::<Vec<_>>();
                if scripts.is_empty() {
                    base.clone()
                } else {
                    std::sync::Arc::new(catpaw_engine::page::InspectorStartup {
                        mapper: base.mapper,
                        scripts,
                    })
                }
            }),
            permissions: if self.config.observe_http {
                self.tabs
                    .get(&self.current)
                    .and_then(|t| t.options.page.permissions.clone())
                    .or_else(|| {
                        self.contexts
                            .get(&group)
                            .map(|ctx| ctx.permissions.for_target())
                    })
            } else {
                None
            },
            ..self.config.clone()
        };
        j.validate()?;
        let tab = self
            .contexts
            .get_mut(&group)
            .context("bad_request: no context")?
            .open(&j, true)?;
        let id = self.current.clone();
        self.invalidate(&id);
        self.crashed.remove(&id);
        if let Some(old) = self.tabs.insert(id, tab) {
            discard_tab(old, false);
        }
        Ok(())
    }
    pub fn travel(&mut self, delta: isize) -> Result<()> {
        let h = self
            .history
            .get_mut(&self.current)
            .context("no_such_element: no history")?;
        let at = h.at.saturating_add_signed(delta).min(h.entries.len() - 1);
        if at != h.at || delta == 0 {
            let url = h.entries[at].clone();
            self.load(&url, None)?;
            self.history.get_mut(&self.current).unwrap().at = at;
        }
        Ok(())
    }
    pub fn list(&self) -> V {
        V::Array(self.tabs.iter().map(|(id,t)|json!({"tab":id,"url":t.url.as_str(),"title":t.title(),"active":id==&self.current})).collect())
    }
    fn reference_frame(&self) -> catpaw_engine::FrameId {
        match self.tab().ok().map(|tab| &tab.content) {
            Some(crate::page::Content::Live(page)) => page.current_frame(),
            _ => catpaw_engine::FrameId(0),
        }
    }
    pub(crate) fn bind_shadow(&mut self, n: NodeId) -> String {
        self.bind_reference(n, "s")
    }
    pub fn bind(&mut self, n: NodeId) -> String {
        self.bind_reference(n, "e")
    }
    fn bind_reference(&mut self, n: NodeId, prefix: &str) -> String {
        let key = (self.current.clone(), self.reference_frame(), n);
        if let Some(id) = self.reverse.get(&key) {
            return id.clone();
        }
        let id = self.id(prefix);
        self.refs.insert(id.clone(), key.clone());
        self.reverse.insert(key, id.clone());
        id
    }
    pub(crate) fn shadow(&self, id: &str) -> Result<NodeId> {
        let (tab, frame, n) = self
            .refs
            .get(id)
            .filter(|_| id.starts_with('s'))
            .context("no such shadow root: unknown reference")?;
        ensure!(
            tab == &self.current && *frame == self.reference_frame(),
            "no such shadow root: different browsing context"
        );
        ensure!(
            self.tab()?.with_frame_dom(|d| d.contains(*n)
                && d.is_connected(*n)
                && d.shadow_host(*n)
                    .and_then(|host| d.element(host))
                    .and_then(|e| e.shadow_root)
                    == Some(*n)),
            "detached shadow root: detached host"
        );
        Ok(*n)
    }
    pub fn node(&self, id: &str) -> Result<NodeId> {
        ensure!(
            !id.starts_with('s'),
            "no_such_element: shadow root reference"
        );
        let (tab, frame, n) = self
            .refs
            .get(id)
            .context("no_such_element: unknown reference")?;
        ensure!(
            tab == &self.current && *frame == self.reference_frame(),
            "no_such_element: different browsing context"
        );
        ensure!(
            self.tab()?
                .with_frame_dom(|d| d.contains(*n) && d.is_connected(*n)),
            "no_such_element: detached element"
        );
        Ok(*n)
    }
    pub fn selector(&self, id: &str) -> Result<String> {
        let node = self.node(id)?;
        Ok(self.tab()?.with_frame_dom(|d| path(d, node)))
    }
    pub fn by(&self, query: &V) -> Result<Vec<NodeId>> {
        if let Some(id) = query["ref"].as_str() {
            return Ok(vec![self.node(id)?]);
        }
        let css = query["selector"].as_str().unwrap_or("*");
        Ok(self.tab()?.with_dom(|d| {
            read::all(d, d.document(), css)
                .into_iter()
                .filter(|&n| {
                    if let Some(role) = query["role"].as_str()
                        && role != role_of(d, n)
                    {
                        return false;
                    }
                    if let Some(name) = query["name"].as_str()
                        && name != name_of(d, n)
                    {
                        return false;
                    }
                    if let Some(text) = query["text"].as_str() {
                        if !read::collapse(&d.text_content(n)).contains(text) {
                            return false;
                        }
                        if d.child_elements(n)
                            .any(|c| read::collapse(&d.text_content(c)).contains(text))
                        {
                            return false;
                        }
                    }
                    true
                })
                .collect()
        }))
    }
    pub fn target(&self, q: &V) -> Result<String> {
        ensure!(
            ["ref", "selector", "role", "name", "text"]
                .iter()
                .any(|k| q[*k].is_string()),
            "bad_request: a target is required"
        );
        let list = self.by(q)?;
        ensure!(
            list.len() == 1,
            "no_such_element: expected one match, got {}",
            list.len()
        );
        Ok(self.tab()?.with_dom(|d| path(d, list[0])))
    }
    pub fn elements(&mut self, query: &V) -> Result<V> {
        let list = self.by(query)?;
        let mut rows = vec![];
        for n in list.into_iter().take(5000) {
            let name = self.bind(n);
            rows.push(self.tab()?.with_dom(|d|json!({"ref":name,"tag":tag(d,n),"role":role_of(d,n),"name":name_of(d,n),"disabled":d.attr(n,"disabled").is_some()})));
        }
        Ok(rows.into())
    }
    pub fn cookie_list(&mut self) -> Result<V> {
        Ok(net::cookies(
            self.tab_mut()?.live()?.net().client().cookies(),
        ))
    }
    pub fn set_cookies(&mut self, values: &V) -> Result<()> {
        let p = self.tab_mut()?.live()?;
        net::add_cookies(p.net().client().cookies(), &p.url(), values)?;
        self.sync();
        Ok(())
    }
}
pub fn path(d: &Dom, n: NodeId) -> String {
    let mut parts = Vec::new();
    let mut id = n;
    while let Some(p) = d.parent(id) {
        let index = d
            .child_elements(p)
            .position(|i| i == id)
            .unwrap_or_default()
            + 1;
        parts.push(format!(":nth-child({index})"));
        id = p;
    }
    parts.reverse();
    parts.join(" > ")
}
pub fn role_of(d: &Dom, n: NodeId) -> &str {
    if let Some(role) = d.attr(n, "role") {
        return role;
    }
    match tag(d, n) {
        "a" if d.attr(n, "href").is_some() => "link",
        "button" => "button",
        "select" => "combobox",
        "option" => "option",
        "textarea" => "textbox",
        "input" => match d.attr(n, "type").unwrap_or("") {
            "radio" => "radio",
            "checkbox" => "checkbox",
            "submit" | "reset" | "button" => "button",
            "range" => "slider",
            "number" => "spinbutton",
            _ => "textbox",
        },
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "img" => "img",
        "table" => "table",
        "tr" => "row",
        "td" => "cell",
        "th" => "columnheader",
        "ul" | "ol" => "list",
        "li" => "listitem",
        "main" => "main",
        "nav" => "navigation",
        "form" => "form",
        "p" => "paragraph",
        "article" => "article",
        _ => "generic",
    }
}
pub fn name_of(d: &Dom, n: NodeId) -> String {
    if let Some(a) = d.attr(n, "aria-label").or(d.attr(n, "alt")) {
        return read::collapse(a);
    }
    if let Some(ids) = d.attr(n, "aria-labelledby") {
        return ids
            .split_ascii_whitespace()
            .filter_map(|id| first(d, d.document(), &format!("#{id}")))
            .map(|n| read::collapse(&d.text_content(n)))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if matches!(tag(d, n), "input" | "textarea" | "select") {
        if let Some(id) = d.attr(n, "id")
            && let Some(label) = first(
                d,
                d.document(),
                &format!("label[for={}]", crate::page::quote(id)),
            )
        {
            return read::collapse(&d.text_content(label));
        }
        if let Some(label) = d.ancestors(n).find(|&id| tag(d, id) == "label") {
            return read::collapse(&d.text_content(label));
        }
        return d
            .attr(n, "placeholder")
            .or(d.attr(n, "title"))
            .unwrap_or_default()
            .into();
    }
    let label = read::collapse(&d.text_content(n));
    if label.is_empty() {
        d.attr(n, "title").unwrap_or_default().into()
    } else {
        label.chars().take(512).collect()
    }
}
