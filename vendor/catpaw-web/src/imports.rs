//! Load imported author sheets as separate cascade inputs. A child never
//! replaces its parent's source text or enters the parent's CSSOM rules.
//! Resolution and loading are page tasks, never a synchronous network wait.
use super::*;
use cssparser::{Delimiter, Parser, Token};

const DEPTH: usize = 16;
const SHEETS: usize = 128;
const BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone)]
struct Import {
    url: Url,
    groups: Vec<String>,
    media: String,
}

fn parse_rule(input: &mut Parser<'_>, base: &Url) -> Option<Import> {
    let href = input.expect_url_or_string().ok()?;
    let mut url = base.join(&href).ok()?;
    url.set_fragment(None);
    let layer = if input
        .try_parse(|p| p.expect_ident_matching("layer"))
        .is_ok()
    {
        Some(String::new())
    } else if input
        .try_parse(|p| p.expect_function_matching("layer"))
        .is_ok()
    {
        Some(
            input
                .parse_nested_block(|p| -> Result<_, cssparser::ParseError<()>> {
                    let start = p.position();
                    p.expect_ident()?;
                    while !p.is_exhausted() {
                        p.expect_delim('.')?;
                        p.expect_ident()?;
                    }
                    Ok(p.slice_from(start).trim().to_string())
                })
                .ok()?,
        )
    } else {
        None
    };
    if input
        .try_parse(|p| p.expect_function_matching("supports"))
        .is_ok()
    {
        let condition = input
            .parse_nested_block(|p| -> Result<_, cssparser::ParseError<()>> {
                let start = p.position();
                while p.next().is_ok() {}
                Ok(p.slice_from(start).trim().to_string())
            })
            .ok()?;
        if !catpaw_style::supports::supports(&condition) {
            return None;
        }
    }
    let mut groups = Vec::new();
    if let Some(layer) = layer {
        groups.push(format!("@layer {layer}"));
    }
    // Let the selector parser handle scope-start, scope-end, nesting and
    // :scope. An empty prelude uses the owner element's scope root.
    if input
        .try_parse(|p| p.expect_function_matching("scope"))
        .is_ok()
    {
        let bounds = input
            .parse_nested_block(|p| -> Result<_, cssparser::ParseError<()>> {
                let start = p.position();
                while let Ok(token) = p.next() {
                    if matches!(
                        token,
                        Token::Semicolon | Token::CurlyBracketBlock | Token::AtKeyword(_)
                    ) {
                        return Err(cssparser::ParseError::custom(()));
                    }
                }
                Ok(p.slice_from(start).trim().to_string())
            })
            .ok()?;
        groups.push(format!("@scope {bounds}"));
    }
    let start = input.position();
    while let Ok(token) = input.next() {
        if matches!(
            token,
            Token::CurlyBracketBlock | Token::AtKeyword(_) | Token::BadString(_) | Token::BadUrl(_)
        ) {
            return None;
        }
    }
    Some(Import {
        url,
        groups,
        media: input.slice_from(start).trim().to_string(),
    })
}

pub(crate) struct Rules {
    entries: Vec<Import>,
    order: String,
    base: Url,
}
impl Rules {
    pub(crate) fn parse(text: &str, base: &Url) -> Option<Self> {
        if !text.as_bytes().contains(&b'@') {
            return None;
        }
        let mut parser = Parser::new(text);
        let mut imports = Vec::new();
        let mut order = String::new();
        while let Ok(Token::AtKeyword(name)) = parser.next() {
            let is_import = name.eq_ignore_ascii_case("import");
            let layer = name.eq_ignore_ascii_case("layer");
            if !is_import
                && (!imports.is_empty() || (!name.eq_ignore_ascii_case("charset") && !layer))
            {
                break;
            }
            let start = parser.position();
            // The tokenizer consumes nested functions and quoted semicolons.
            // A block (including a layer block) ends the legal import prefix.
            let rule = parser
                .parse_until_before(
                    Delimiter::Semicolon | Delimiter::CurlyBracketBlock,
                    |p| -> Result<_, cssparser::ParseError<()>> {
                        let rule = if is_import { parse_rule(p, base) } else { None };
                        while p.next().is_ok() {}
                        Ok(rule)
                    },
                )
                .ok()
                .flatten();
            if !parser.is_exhausted() && parser.expect_semicolon().is_err() {
                break;
            }
            if layer {
                order.push_str("@layer");
                order.push_str(parser.slice_from(start));
                order.push('\n');
            }
            if let Some(rule) = rule {
                imports.push(rule);
                if imports.len() >= SHEETS {
                    break;
                }
            }
        }
        (!imports.is_empty()).then(|| Self {
            entries: imports,
            order,
            base: base.clone(),
        })
    }
}

/// Preserve the nested cascade context for a dependency that is parsed
/// as an independent sheet with its own base URL.
fn grouped(text: String, headers: &[String]) -> Rc<str> {
    if headers.is_empty() {
        return text.into();
    }
    let mut wrapped = String::with_capacity(text.len() + 64);
    for prelude in headers {
        wrapped.push_str(prelude);
        wrapped.push_str(" {\n");
    }
    wrapped.push_str(&text);
    for _ in headers {
        wrapped.push_str("\n}");
    }
    wrapped.into()
}

/// One edge in the import graph. Two appearances of the same URL have
/// distinct rules and sheet identities, even when the HTTP cache is shared.
#[derive(Default, Clone)]
pub(crate) struct Children(Rc<RefCell<Vec<Rc<Child>>>>);

pub(crate) struct Child {
    pub href: Url,
    pub nested: Children,
    pub asset: RefCell<Option<Asset>>,
    pub object: Cell<Option<ObjectId>>,
    pub detached: Cell<bool>,
    media: String,
    groups: Vec<String>,
    parent: Option<std::rc::Weak<Child>>,
}

pub(crate) struct Asset {
    pub base: Url,
    pub text: Rc<str>,
    pub clean: bool,
}

impl Children {
    pub(crate) fn find(&self, url: &str, index: usize) -> Option<Rc<Child>> {
        let mut href = Url::parse(url).ok()?;
        href.set_fragment(None);
        self.0
            .borrow()
            .iter()
            .filter(|c| !c.detached.get() && c.href == href)
            .nth(index)
            .cloned()
    }
}

pub(crate) fn children(page: &PageState, node: NodeId) -> Option<Children> {
    page.styles
        .imports
        .borrow()
        .get(&node)
        .map(|bundle| bundle.children.clone())
}

impl Child {
    fn disabled(&self, page: &PageState) -> bool {
        if self.detached.get() {
            return true;
        }
        if let Some(id) = self.object.get() {
            cssom::import_disabled(page, id)
        } else {
            !media_applies(page, Some(&self.media))
        }
    }
    fn parent_disabled(&self, page: &PageState) -> bool {
        let mut ancestor = self.parent.as_ref().and_then(std::rc::Weak::upgrade);
        while let Some(p) = ancestor {
            if p.disabled(page) {
                return true;
            }
            ancestor = p.parent.as_ref().and_then(std::rc::Weak::upgrade);
        }
        false
    }
}

struct Sheet {
    resource: Option<Rc<Child>>,
    url: Url,
    text: Rc<str>,
    media: Vec<String>,
}

type Pending = Box<dyn FnOnce(&mut Cx<'_>)>;

pub(super) struct Bundle {
    children: Children,
    serial: u64,
    queued: Option<Pending>,
    pub(super) source: Rc<str>,
    loading: bool,
    token: Option<u64>,
    inline: bool,
    blocks_inline: bool,
    sheets: Vec<Sheet>,
}

// A parser blocked on CSS pumps resource completions, not arbitrary
// timer or script tasks. Let it advance just the queued dependency
// callbacks. The ordinary task consumes the same Option if it runs first.
fn queued(page: &PageState) -> Option<(NodeId, u64)> {
    let entries = page.styles.imports.borrow();
    let links = page.styles.links.borrow();
    entries.iter().find_map(|(&node, b)| {
        (b.queued.is_some()
            && (b.blocks_inline || links.get(&node).is_some_and(|l| l.blocks_scripts)))
        .then_some((node, b.serial))
    })
}

pub(super) fn pending(page: &PageState) -> bool {
    queued(page).is_some()
}

pub(super) fn pump(cx: &mut Cx<'_>) -> bool {
    if let Some((node, serial)) = queued(cx.page) {
        run(cx, node, serial);
        true
    } else {
        false
    }
}

fn run(cx: &mut Cx<'_>, node: NodeId, serial: u64) {
    let action = cx
        .page
        .styles
        .imports
        .borrow_mut()
        .get_mut(&node)
        .filter(|b| b.serial == serial)
        .and_then(|b| b.queued.take());
    if let Some(action) = action {
        action(cx);
    }
}

fn queue(page: &PageState, node: NodeId, serial: u64, action: impl FnOnce(&mut Cx<'_>) + 'static) {
    let mut entries = page.styles.imports.borrow_mut();
    let Some(entry) = entries.get_mut(&node).filter(|b| b.serial == serial) else {
        return;
    };
    entry.queued = Some(Box::new(action));
    drop(entries);
    crate::event_loop::queue_task(page, "stylesheet dependency", move |cx| {
        run(cx, node, serial)
    });
}

pub(super) fn release_parser(page: &PageState) {
    for item in page.styles.imports.borrow_mut().values_mut() {
        item.blocks_inline = false;
    }
}

pub(crate) fn forget(page: &PageState, el: NodeId) {
    let old = page.styles.imports.borrow_mut().remove(&el);
    if let Some(job) = old {
        if let Some(token) = job.token {
            net::abort_request(page, token);
        }
        if job.loading && job.inline {
            if job.blocks_inline {
                unblock_parser(page);
            }
            scripting::unblock_load(page);
        }
        page.styles.version.set(None);
    }
}

pub(crate) enum Owner {
    Link { url: Url, clean: bool },
    Style { blocking: bool },
}

fn unblock_parser(page: &PageState) {
    let count = &page.styles.blocking;
    count.set(count.get().saturating_sub(1));
}

struct Fetch {
    resource: Rc<Child>,
    url: Url,
    ancestors: Vec<Url>,
    groups: Vec<String>,
    media: Vec<String>,
}

enum Step {
    Fetch(Fetch),
    Include(Sheet),
}

struct Work {
    element: NodeId,
    serial: u64,
    owner: Owner,
    todo: Vec<Step>,
    complete: Vec<Sheet>,
    issued: usize,
    bytes: usize,
    failed: bool,
}

pub(crate) fn start(
    page: &PageState,
    element: NodeId,
    base: &Url,
    source: Rc<str>,
    rules: Rules,
    owner: Owner,
) {
    forget(page, element);
    let serial = page.styles.serial.get().wrapping_add(1);
    page.styles.serial.set(serial);
    let inline = matches!(owner, Owner::Style { .. });
    let blocks_inline = matches!(owner, Owner::Style { blocking: true });
    if blocks_inline {
        page.styles.blocking.set(page.styles.blocking.get() + 1);
    }
    let children = Children::default();
    page.styles.imports.borrow_mut().insert(
        element,
        Bundle {
            children: children.clone(),
            serial,
            source,
            loading: true,
            queued: None,
            token: None,
            inline,
            blocks_inline,
            sheets: Vec::new(),
        },
    );
    let mut work = Work {
        element,
        serial,
        owner,
        todo: Vec::new(),
        complete: Vec::new(),
        issued: 0,
        bytes: 0,
        failed: false,
    };
    let mut path = Vec::new();
    if !inline {
        let mut first = base.clone();
        first.set_fragment(None);
        path.push(first);
    }
    work.push(rules, &path, &[], &[], &children, None);
    queue(page, element, serial, move |cx| work.advance(cx));
}

impl Work {
    fn current(&self, page: &PageState) -> bool {
        page.styles
            .imports
            .borrow()
            .get(&self.element)
            .is_some_and(|entry| entry.serial == self.serial && entry.loading)
    }

    // A depth-first stack preserves cascade order without recursive JS
    // callback execution. Cycles are local to a branch. Repeated siblings
    // may intentionally apply the same rules in different layers.
    fn push(
        &mut self,
        rules: Rules,
        path: &[Url],
        groups: &[String],
        media: &[String],
        children: &Children,
        parent: Option<&Rc<Child>>,
    ) {
        if path.len() >= DEPTH {
            self.failed = true;
            return;
        }
        let left = SHEETS - self.issued;
        self.failed |= rules.entries.len() > left;
        for rule in rules.entries.into_iter().take(left).rev() {
            if path.contains(&rule.url) {
                continue;
            }
            let mut qualifiers = media.to_vec();
            if !rule.media.is_empty() {
                qualifiers.push(rule.media.clone());
            }
            // An import with a named layer declares its position even if
            // the resource later fails or contains no rules in that layer.
            let layer = rule
                .groups
                .first()
                .filter(|g| g.starts_with("@layer ") && g.len() > 7)
                .map(|g| Sheet {
                    resource: None,
                    url: rules.base.clone(),
                    text: grouped(format!("{g};"), groups),
                    media: qualifiers.clone(),
                });
            let mut nesting = groups.to_vec();
            nesting.extend(rule.groups);
            self.issued += 1;
            let resource = Rc::new(Child {
                href: rule.url.clone(),
                nested: Children::default(),
                asset: RefCell::new(None),
                object: Cell::new(None),
                detached: Cell::new(false),
                media: rule.media,
                groups: nesting.clone(),
                parent: parent.map(Rc::downgrade),
            });
            children.0.borrow_mut().push(resource.clone());
            self.todo.push(Step::Fetch(Fetch {
                resource,
                url: rule.url,
                ancestors: path.to_vec(),
                groups: nesting,
                media: qualifiers,
            }));
            if let Some(sheet) = layer {
                self.todo.push(Step::Include(sheet));
            }
        }
        children.0.borrow_mut().reverse();
        // Order declarations before the first import have to precede
        // every dependency, not just the owner's ordinary declarations.
        if !rules.order.is_empty() {
            self.todo.push(Step::Include(Sheet {
                resource: None,
                url: rules.base,
                text: grouped(rules.order, groups),
                media: media.to_vec(),
            }));
        }
    }

    fn advance(mut self, cx: &mut Cx<'_>) {
        let page = cx.page;
        if !self.current(page) {
            return;
        }
        while let Some(next) = self.todo.pop() {
            let req = match next {
                Step::Include(sheet) => {
                    self.complete.push(sheet);
                    continue;
                }
                Step::Fetch(req) => req,
            };
            if req.resource.detached.get() {
                continue;
            }
            if !crate::csp::external(page, "style-src-elem", &req.url, None) {
                self.failed = true;
                continue;
            }
            if page.workers.controlled() && matches!(req.url.scheme(), "http" | "https") {
                crate::workers::dispatch_resource(
                    page,
                    req.url.clone(),
                    "style",
                    move |cx, reply| {
                        if !self.current(cx.page) {
                            return;
                        }
                        if let Some(response) = reply {
                            self.receive(cx, req, response);
                        } else {
                            self.fetch(cx.page, req);
                        }
                    },
                );
            } else {
                self.fetch(page, req);
            }
            return;
        }
        let element = self.element;
        let (source, blocks_inline) = {
            let mut entries = page.styles.imports.borrow_mut();
            let Some(entry) = entries
                .get_mut(&element)
                .filter(|b| b.serial == self.serial)
            else {
                return;
            };
            entry.sheets = self.complete;
            entry.loading = false;
            entry.token = None;
            (
                entry.source.clone(),
                std::mem::take(&mut entry.blocks_inline),
            )
        };
        match self.owner {
            Owner::Link { url, clean } => {
                finish_link(cx, element, &url, Some(source), clean, !self.failed)
            }
            Owner::Style { .. } => {
                if blocks_inline {
                    unblock_parser(page);
                }
                page.styles.version.set(None);
                page.styles
                    .edits
                    .set(page.styles.edits.get().wrapping_add(1));
                if cx.dom().contains(element) {
                    events::fire(
                        cx,
                        EventTargetRef::Node(element),
                        if self.failed { "error" } else { "load" },
                        false,
                        false,
                    );
                }
                scripting::unblock_load(page);
            }
        }
    }

    fn fetch(self, page: &PageState, req: Fetch) {
        if req.url.scheme() == "file" {
            let result = if page.url.borrow().scheme() == "file" {
                page.config
                    .local_stylesheet
                    .as_ref()
                    .map(|(root, load)| load(root, &req.url))
            } else {
                None
            };
            let response = result.unwrap_or_else(|| Err("File stylesheet unavailable".into()));
            queue(page, self.element, self.serial, move |cx| {
                self.receive(cx, req, response)
            });
            return;
        }
        if let Some(response) = net::local_response(page, &req.url) {
            queue(page, self.element, self.serial, move |cx| {
                self.receive(cx, req, response)
            });
            return;
        }
        let mut request = NetRequest::get(req.url.clone(), RequestKind::Style);
        request.referrer = crate::referrer::for_document(page, &req.url);
        request
            .headers
            .push(("Accept".into(), "text/css,*/*;q=0.1".into()));
        let element = self.element;
        let serial = self.serial;
        let token = net::start_request(page, request, move |cx, result| {
            self.receive(cx, req, result)
        });
        if let Some(entry) = page
            .styles
            .imports
            .borrow_mut()
            .get_mut(&element)
            .filter(|b| b.serial == serial)
        {
            entry.token = token;
        }
    }

    fn receive(mut self, cx: &mut Cx<'_>, mut req: Fetch, result: NetResult) {
        let page = cx.page;
        if !self.current(page) {
            return;
        }
        if let Some(entry) = page.styles.imports.borrow_mut().get_mut(&self.element) {
            entry.token = None;
        }
        let received = result.ok().and_then(|response| {
            self.bytes = self.bytes.saturating_add(response.body.len());
            if self.bytes > BYTES
                || !crate::cors::resource_allowed(&crate::cors::request_origin(page), &response)
            {
                return None;
            }
            let mut base = response.url.clone();
            base.set_fragment(None);
            if base != req.url && !crate::csp::external(page, "style-src-elem", &base, None) {
                return None;
            }
            let text = sheet_text(page, &response)?;
            let origin = page.url.borrow().origin();
            let clean = !response.cross_origin_redirect
                && ((base.scheme() == "data" && req.url.scheme() == "data")
                    || (matches!(base.scheme(), "http" | "https" | "blob")
                        && req.url.origin() == origin
                        && base.origin() == origin));
            Some((base, text, clean))
        });
        if let Some((base, text, clean)) = received {
            if !req.ancestors.contains(&base) {
                let children = Rules::parse(&text, &base);
                let raw = Rc::<str>::from(text);
                let painted = if req.groups.is_empty() {
                    raw.clone()
                } else {
                    grouped(raw.to_string(), &req.groups)
                };
                let asset = Asset {
                    base: base.clone(),
                    text: raw,
                    clean,
                };
                if let Some(id) = req.resource.object.get() {
                    cssom::complete_import(page, id, &asset);
                }
                req.resource.asset.replace(Some(asset));
                self.todo.push(Step::Include(Sheet {
                    resource: Some(req.resource.clone()),
                    url: base.clone(),
                    text: painted,
                    media: req.media.clone(),
                }));
                if let Some(rules) = children {
                    req.ancestors.push(base);
                    self.push(
                        rules,
                        &req.ancestors,
                        &req.groups,
                        &req.media,
                        &req.resource.nested,
                        Some(&req.resource),
                    );
                }
            }
        } else {
            self.failed = true;
        }
        self.advance(cx);
    }
}

/// Imported items participate in layout immediately before their owner.
/// Keep separate keys even for matching texts in different cascade slots.
pub(super) fn append(
    page: &PageState,
    dom: &Dom,
    node: NodeId,
    output: &mut Vec<(u64, Rc<str>)>,
    scopes: &mut HashMap<u64, NodeId>,
    bases: &mut HashMap<u64, Url>,
) {
    let map = page.styles.imports.borrow();
    let Some(entry) = map.get(&node) else {
        return;
    };
    if entry.loading
        || (entry.inline
            && dom.is_html_element(node, "style")
            && child_text_content(dom, node) != entry.source.as_ref())
    {
        return;
    }
    for (i, sheet) in entry.sheets.iter().enumerate() {
        if sheet.resource.is_none()
            && !sheet
                .media
                .iter()
                .all(|query| media_applies(page, Some(query)))
        {
            continue;
        }
        let mut hasher = DefaultHasher::new();
        let mut text = sheet.text.clone();
        if let Some(child) = &sheet.resource {
            if child.disabled(page) || child.parent_disabled(page) {
                continue;
            }
            if let Some(id) = child.object.get()
                && child.asset.borrow().as_ref().is_some_and(|a| a.clean)
            {
                let Some((_, edited)) = cssom::engine_view(page, id) else {
                    continue;
                };
                text = grouped(edited, &child.groups);
                text.hash(&mut hasher);
            }
        }
        let owner = dom.parent_element(node);
        (node, entry.serial, i, owner).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(root) = owner {
            scopes.insert(key, root);
        }
        bases.insert(key, sheet.url.clone());
        crate::fonts::style_source(page, key, &sheet.url, &text);
        output.push((key, text));
    }
}
