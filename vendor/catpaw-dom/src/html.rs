//! HTML parsing: an html5ever [`TreeSink`] over the arena.
//!
//! The tree builder calls the sink through `&self`, so the arena sits behind
//! a shared `RefCell`. One-shot parses ([`parse_html`]) own the arena and get
//! it back from [`TreeSink::finish`]. A page that runs scripts shares its
//! arena with the parser instead and drives it through [`HtmlStream`], which
//! pauses at every `</script>` so the script can run before parsing resumes.

mod patch;
mod simple;
pub use simple::{PlainFragment, plain_fragment};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use html5ever::driver::parse_fragment_for_element;
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::tokenizer::{BufferQueue, Tokenizer};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts};
use html5ever::{ParseOpts, parse_document, parse_fragment};
use markup5ever::interface::{
    ElemName, ElementFlags, NodeOrText, QuirksMode, TokenizerResult, TreeSink,
};
use markup5ever::{Attribute, LocalName, Namespace, QualName, ns};
use url::Url;

use crate::arena::{Attr, DoctypeData, Dom, ElementData, FragmentKind, NodeId, NodeKind};

/// Options for [`parse_html`].
#[derive(Debug, Clone)]
pub struct HtmlParseOptions {
    /// Whether `<noscript>` content is parsed as raw text (scripting on) or
    /// as markup (scripting off). Browsers with JavaScript enabled use `true`.
    pub scripting_enabled: bool,
    /// Parse as an `<iframe srcdoc>` document.
    pub iframe_srcdoc: bool,
    /// Document URL, recorded on the Document node.
    pub url: Option<Url>,
}

impl Default for HtmlParseOptions {
    fn default() -> Self {
        Self {
            scripting_enabled: true,
            iframe_srcdoc: false,
            url: None,
        }
    }
}

/// The outcome of a parse: the arena plus the parse errors html5ever reported.
#[derive(Debug)]
pub struct ParseResult {
    pub dom: Dom,
    pub errors: Vec<Cow<'static, str>>,
}

/// An owned element name, returned from [`TreeSink::elem_name`] because the
/// arena lives behind a `RefCell` and cannot hand out borrows.
pub struct OwnedElemName {
    ns: Namespace,
    local: LocalName,
}

impl fmt::Debug for OwnedElemName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}}}{}", &*self.ns, &*self.local)
    }
}

impl ElemName for OwnedElemName {
    fn ns(&self) -> &Namespace {
        &self.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.local
    }
}

/// The elements that may have a shadow tree, besides custom elements.
const HOSTS: &[&str] = &[
    "article",
    "aside",
    "blockquote",
    "body",
    "div",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "main",
    "nav",
    "p",
    "section",
    "span",
];

pub fn is_valid_custom_element_name(name: &str) -> bool {
    const RESERVED: &[&str] = &[
        "annotation-xml",
        "color-profile",
        "font-face",
        "font-face-src",
        "font-face-uri",
        "font-face-format",
        "font-face-name",
        "missing-glyph",
    ];
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() || !name.contains('-') || RESERVED.contains(&name) {
        return false;
    }
    // The first character is already an ASCII lower alpha, so the
    // remaining valid element-local-name rule excludes only these
    // delimiters. Custom element names additionally forbid ASCII capitals.
    chars.all(|c| {
        !c.is_ascii_uppercase()
            && !matches!(c, '\0' | '\t' | '\n' | '\x0c' | '\r' | ' ' | '/' | '>')
    })
}

/// Native shadow hosts and valid autonomous custom elements.
pub fn accepts_shadow_root(data: &ElementData) -> bool {
    let name = &*data.name.local;
    data.is_html() && (HOSTS.contains(&name) || is_valid_custom_element_name(name))
}

fn adopt_parser_child(dom: &mut Dom, parent: NodeId, node: NodeId) {
    let doc = dom.owner_document(parent);
    if dom.owner_document(node) != doc {
        dom.adopt_subtree(node, doc);
    }
}

fn note_parser_registry(dom: &mut Dom, parent: NodeId, node: NodeId) {
    adopt_parser_child(dom, parent, node);
    if !dom.has_defer_registry() {
        return;
    }
    let deferred = dom.element(parent).is_some_and(|e| e.defer_registry)
        || matches!(
            dom.kind(parent),
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
                defer_registry: true,
                ..
            })
        );
    if deferred && let Some(data) = dom.element_mut(node) {
        data.defer_registry = true;
        dom.mark_defer_registry();
    }
}

/// The html5ever tree sink.
pub struct Sink {
    dom: Rc<RefCell<Dom>>,
    /// The node the tree builder treats as the document: the Document node,
    /// or a scratch fragment when parsing a fragment into a shared arena.
    document: NodeId,
    scratch: bool,
    declarative: bool,
    errors: RefCell<Vec<Cow<'static, str>>>,
    current_line: Cell<u64>,
    xml_cdata: Cell<bool>,
    // Present only in the XML pipeline. The tree builder resolves but
    // discards namespace declarations. Keep them for the DOM sink.
    xml_declarations: Option<RefCell<Vec<Attribute>>>,
    patches: RefCell<std::collections::HashMap<NodeId, patch::Patch>>,
}

impl Sink {
    /// A sink that owns its arena.
    pub fn new(dom: Dom) -> Self {
        Self::shared(Rc::new(RefCell::new(dom)))
    }

    /// A sink that parses into an arena shared with the caller.
    pub fn shared(dom: Rc<RefCell<Dom>>) -> Self {
        let document = dom.borrow().document();
        Self::for_document(dom, document)
    }

    /// A sink that parses into `document`, one of the documents of an arena
    /// shared with the caller.
    pub fn for_document(dom: Rc<RefCell<Dom>>, document: NodeId) -> Self {
        Self {
            dom,
            document,
            scratch: false,
            declarative: true,
            errors: RefCell::new(Vec::new()),
            current_line: Cell::new(1),
            xml_cdata: Cell::new(false),
            xml_declarations: None,
            patches: Default::default(),
        }
    }

    /// A sink whose "document" is `root`, a detached scratch node in a
    /// shared arena (fragment parsing).
    fn scratch(dom: Rc<RefCell<Dom>>, root: NodeId) -> Self {
        Self {
            dom,
            document: root,
            scratch: true,
            declarative: false,
            errors: RefCell::new(Vec::new()),
            current_line: Cell::new(1),
            xml_cdata: Cell::new(false),
            xml_declarations: None,
            patches: Default::default(),
        }
    }

    /// The line of the token being processed (1-based).
    pub fn current_line(&self) -> u64 {
        self.current_line.get()
    }

    pub fn take_errors(&self) -> Vec<Cow<'static, str>> {
        std::mem::take(&mut *self.errors.borrow_mut())
    }

    fn with<R>(&self, f: impl FnOnce(&mut Dom) -> R) -> R {
        f(&mut self.dom.borrow_mut())
    }
}

fn append_text(dom: &mut Dom, parent: NodeId, text: &str) {
    if let Some(last) = dom.last_child(parent)
        && dom.node(last).is_text()
        && !dom.node(last).cdata
        && let NodeKind::Text(s) = &mut dom.node_mut(last).kind
    {
        s.push_str(text);
        return;
    }
    let n = dom.create_text(text);
    adopt_parser_child(dom, parent, n);
    dom.append_child(parent, n);
}

fn convert_attrs(attrs: Vec<Attribute>) -> Vec<Attr> {
    attrs
        .into_iter()
        .map(|a| Attr::new(a.name, String::from(&*a.value)))
        .collect()
}

impl TreeSink for Sink {
    type Handle = NodeId;
    type Output = ParseResult;
    type ElemName<'a>
        = OwnedElemName
    where
        Self: 'a;

    fn finish(self) -> ParseResult {
        // A shared arena stays with its other owners; the caller of a shared
        // parse ignores the (empty) arena returned here.
        let dom = match Rc::try_unwrap(self.dom) {
            Ok(cell) => cell.into_inner(),
            Err(_) => Dom::new(),
        };
        ParseResult {
            dom,
            errors: self.errors.into_inner(),
        }
    }

    fn parse_error(&self, msg: Cow<'static, str>) {
        self.errors.borrow_mut().push(msg);
    }

    fn get_document(&self) -> NodeId {
        self.document
    }

    fn elem_name<'a>(&'a self, target: &'a NodeId) -> OwnedElemName {
        let dom = self.dom.borrow();
        let el = dom
            .element(*target)
            .expect("elem_name called on a non-element node");
        OwnedElemName {
            ns: el.name.ns.clone(),
            local: el.name.local.clone(),
        }
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> NodeId {
        self.with(|dom| {
            // The XML parser presents namespace declarations before
            // ordinary attributes, in declaration order within each group.
            let attrs = if let Some(pending) = &self.xml_declarations {
                let mut declarations = pending.take();
                if declarations.is_empty() {
                    attrs
                } else {
                    declarations.extend(attrs);
                    declarations
                }
            } else {
                attrs
            };
            let mut data = ElementData::new(name, convert_attrs(attrs));
            data.script_force_async = false;
            // This is a parser operation. A later setAttribute only
            // changes reflection, not the associated registry.
            data.defer_registry = data.is_html() && data.has_attr("customelementregistry");
            data.mathml_annotation_xml_integration_point =
                flags.mathml_annotation_xml_integration_point;
            let id = dom.create(NodeKind::Element(data));
            if flags.template {
                let contents = dom.create_fragment(FragmentKind::TemplateContents { host: id });
                dom.element_mut(id).unwrap().template_contents = Some(contents);
            }
            id
        })
    }

    fn create_comment(&self, text: StrTendril) -> NodeId {
        self.with(|dom| dom.create_comment(&*text))
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> NodeId {
        self.with(|dom| {
            dom.create(NodeKind::ProcessingInstruction {
                target: String::from(&*target),
                data: String::from(&*data),
            })
        })
    }

    fn append(&self, parent: &NodeId, child: NodeOrText<NodeId>) {
        let redirect = self.patches.borrow().get(parent).copied();
        self.with(|dom| {
            let parent = redirect.map_or(*parent, |r| r.parent);
            if !dom.contains(parent) {
                return;
            }
            let before = redirect.and_then(|r| r.before(dom));
            match child {
                NodeOrText::AppendNode(n) => {
                    if let Some(fragment) = dom.element(n).and_then(|el| el.template_contents)
                        && dom.attr(n, "for").is_some()
                        && let Some(patch) = patch::Patch::prepare(dom, parent, n)
                    {
                        self.patches.borrow_mut().insert(fragment, patch);
                        return;
                    }
                    note_parser_registry(dom, parent, n);
                    if before.is_none() {
                        dom.append_child(parent, n);
                    } else {
                        dom.insert_before(parent, n, before);
                    }
                }
                NodeOrText::AppendText(t) if self.xml_cdata.get() => {
                    let node = dom.create_cdata(&*t);
                    dom.insert_before(parent, node, before);
                }
                NodeOrText::AppendText(t) => {
                    if let Some(next) = before {
                        if let Some(prev) = dom.prev_sibling(next)
                            && let NodeKind::Text(s) = &mut dom.node_mut(prev).kind
                        {
                            s.push_str(&t);
                            return;
                        }
                        let node = dom.create_text(&*t);
                        adopt_parser_child(dom, parent, node);
                        dom.insert_before(parent, node, Some(next));
                    } else {
                        append_text(dom, parent, &t);
                    }
                }
            }
        })
    }

    fn pop(&self, target: &NodeId) {
        if self.patches.borrow().is_empty() {
            return;
        }
        self.with(|dom| {
            if dom.contains(*target)
                && let Some(fragment) = dom.element(*target).and_then(|el| el.template_contents)
                && let Some(patch) = self.patches.borrow_mut().remove(&fragment)
            {
                patch.finish(dom);
            }
        })
    }

    fn append_based_on_parent_node(
        &self,
        element: &NodeId,
        prev_element: &NodeId,
        child: NodeOrText<NodeId>,
    ) {
        let has_parent = self.dom.borrow().parent(*element).is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        let doc = self.document;
        self.with(|dom| {
            let n = dom.create(NodeKind::Doctype(Box::new(DoctypeData {
                name: String::from(&*name),
                public_id: String::from(&*public_id),
                system_id: String::from(&*system_id),
            })));
            dom.append_child(doc, n);
        });
    }

    fn mark_script_already_started(&self, node: &NodeId) {
        self.with(|dom| dom.set_script_already_started(*node, true));
    }

    fn get_template_contents(&self, target: &NodeId) -> NodeId {
        self.dom
            .borrow()
            .element(*target)
            .and_then(|e| e.template_contents)
            .expect("get_template_contents called on a non-template element")
    }

    fn same_node(&self, x: &NodeId, y: &NodeId) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        if !self.scratch {
            self.with(|dom| {
                if let Some(data) = dom.document_data_of_mut(self.document) {
                    data.quirks_mode = mode;
                }
            });
        }
    }

    fn append_before_sibling(&self, sibling: &NodeId, new_node: NodeOrText<NodeId>) {
        self.with(|dom| {
            let parent = dom
                .parent(*sibling)
                .expect("append_before_sibling: sibling has no parent");
            match new_node {
                NodeOrText::AppendNode(n) => {
                    note_parser_registry(dom, parent, n);
                    dom.insert_before(parent, n, Some(*sibling))
                }
                NodeOrText::AppendText(t) => {
                    if let Some(prev) = dom.prev_sibling(*sibling)
                        && let NodeKind::Text(s) = &mut dom.node_mut(prev).kind
                    {
                        s.push_str(&t);
                        return;
                    }
                    let n = dom.create_text(&*t);
                    adopt_parser_child(dom, parent, n);
                    dom.insert_before(parent, n, Some(*sibling));
                }
            }
        });
    }

    fn add_attrs_if_missing(&self, target: &NodeId, attrs: Vec<Attribute>) {
        self.with(|dom| {
            let mut has_on = false;
            let el = dom
                .element_mut(*target)
                .expect("add_attrs_if_missing called on a non-element node");
            for a in attrs {
                if !el.attrs.iter().any(|existing| existing.name == a.name) {
                    if a.name.ns.is_empty() && a.name.local.starts_with("on") {
                        has_on = true;
                    }
                    el.attrs.push(Attr::new(a.name, &*a.value));
                }
            }
            if has_on {
                dom.note_on_attr();
            }
        });
    }

    fn associate_with_form(
        &self,
        target: &NodeId,
        form: &NodeId,
        _nodes: (&NodeId, Option<&NodeId>),
    ) {
        self.with(|dom| {
            if let Some(el) = dom.element_mut(*target) {
                el.form_owner = Some(*form);
            }
        });
    }

    fn remove_from_parent(&self, target: &NodeId) {
        self.with(|dom| dom.detach(*target));
    }

    fn reparent_children(&self, node: &NodeId, new_parent: &NodeId) {
        self.with(|dom| dom.reparent_children(*node, *new_parent));
    }

    fn is_mathml_annotation_xml_integration_point(&self, handle: &NodeId) -> bool {
        self.dom
            .borrow()
            .element(*handle)
            .is_some_and(|e| e.mathml_annotation_xml_integration_point)
    }

    fn set_current_line(&self, line_number: u64) {
        self.current_line.set(line_number);
    }

    fn maybe_clone_an_option_into_selectedcontent(&self, option: &NodeId) {
        self.with(|dom| clone_option_into_selectedcontent(dom, *option));
    }

    fn allow_declarative_shadow_roots(&self, _parent: &NodeId) -> bool {
        self.declarative
    }

    fn attach_declarative_shadow(
        &self,
        host: &NodeId,
        template: &NodeId,
        attrs: &[Attribute],
    ) -> bool {
        self.with(|dom| {
            let Some(data) = dom.element(*host) else {
                return false;
            };
            if data.shadow_root.is_some()
                || !accepts_shadow_root(data)
                || dom.disabled_shadow.contains(&data.name.local.to_string())
            {
                return false;
            }
            let Some(root) = dom.element(*template).and_then(|t| t.template_contents) else {
                return false;
            };
            let attr = |name: &str| attrs.iter().find(|a| &*a.name.local == name);
            let Some(mode) = attr("shadowrootmode") else {
                return false;
            };
            let open = mode.value.eq_ignore_ascii_case("open");
            if !open && !mode.value.eq_ignore_ascii_case("closed") {
                return false;
            }
            // The tree builder continues inserting into the template's
            // content fragment. Give that same fragment its new host now.
            let defer_registry = attr("shadowrootcustomelementregistry").is_some();
            dom.note_shadow_root(defer_registry);
            dom.node_mut(root).kind = NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
                host: *host,
                open,
                declarative: true,
                manual: attr("shadowrootslotassignment")
                    .is_some_and(|a| a.value.eq_ignore_ascii_case("manual")),
                clonable: attr("shadowrootclonable").is_some(),
                serializable: attr("shadowrootserializable").is_some(),
                delegates_focus: attr("shadowrootdelegatesfocus").is_some(),
                defer_registry,
            });
            dom.adopt_subtree(root, dom.owner_document(*host));
            dom.element_mut(*host).unwrap().shadow_root = Some(root);
            true
        })
    }
}

/// <https://html.spec.whatwg.org/multipage/#maybe-clone-an-option-into-selectedcontent>
///
/// Called by the parser when an `<option>` is popped. If the option is its
/// `<select>`'s selected option and the select has a `<selectedcontent>`,
/// the selectedcontent's children are replaced by clones of the option's.
fn clone_option_into_selectedcontent(dom: &mut Dom, option: NodeId) {
    let Some(select) = dom.option_owner(option) else {
        return;
    };
    if dom.attr(select, "multiple").is_some() {
        return;
    }
    let options: Vec<NodeId> = dom
        .descendants(select)
        .filter(|&n| dom.is_html_element(n, "option") && dom.option_owner(n) == Some(select))
        .collect();
    let has_selected_attr = |o: NodeId| dom.element(o).is_some_and(|e| e.has_attr("selected"));
    let is_selected = has_selected_attr(option)
        || (options.first() == Some(&option) && !options.iter().any(|&o| has_selected_attr(o)));
    if !is_selected {
        return;
    }
    let targets = dom
        .descendants(select)
        .filter(|&n| {
            dom.is_html_element(n, "selectedcontent")
                && dom.selectedcontent_owner(n) == Some(select)
        })
        .collect::<Vec<_>>();
    for selectedcontent in targets {
        let old: Vec<_> = dom.children(selectedcontent).collect();
        for c in old {
            dom.detach(c);
        }
        let kids: Vec<_> = dom
            .children(option)
            .filter(|&c| !dom.excluded_from_selectedcontent(c))
            .collect();
        for c in kids {
            let clone = dom.clone_for_selectedcontent(c);
            dom.append_child(selectedcontent, clone);
        }
    }
}

fn parse_opts(options: &HtmlParseOptions) -> ParseOpts {
    ParseOpts {
        tokenizer: Default::default(),
        tree_builder: TreeBuilderOpts {
            scripting_enabled: options.scripting_enabled,
            iframe_srcdoc: options.iframe_srcdoc,
            ..Default::default()
        },
    }
}

/// Parses a complete HTML document from a string.
pub fn parse_html(input: &str, options: &HtmlParseOptions) -> ParseResult {
    let sink = Sink::new(Dom::for_input(options.url.clone(), input.as_bytes()));
    parse_document(sink, parse_opts(options)).one(StrTendril::from(input))
}

/// Parses a complete HTML document from bytes, decoding them as UTF-8 with
/// replacement characters. Encoding sniffing is layered on top by the fetch
/// pipeline.
pub fn parse_html_bytes(input: &[u8], options: &HtmlParseOptions) -> ParseResult {
    let sink = Sink::new(Dom::for_input(options.url.clone(), input));
    parse_document(sink, parse_opts(options))
        .from_utf8()
        .one(input)
}

/// Parses `input` as a fragment in the context of an element named by
/// `context` (`"div"`, `"svg path"`, `"math mi"`, `"template"`, ...), the way
/// `innerHTML` does. The resulting document holds a synthetic `<html>` root
/// whose children are the parsed nodes.
pub fn parse_html_fragment(input: &str, context: &str, options: &HtmlParseOptions) -> ParseResult {
    let (ns, local) = match context.split_once(' ') {
        Some(("svg", local)) => (ns!(svg), local),
        Some(("math", local)) => (ns!(mathml), local),
        Some((_, local)) => (ns!(html), local),
        None => (ns!(html), context),
    };
    let context_name = QualName::new(None, ns, LocalName::from(local));
    let mut sink = Sink::new(Dom::with_url(options.url.clone()));
    sink.declarative = false;
    parse_fragment(
        sink,
        parse_opts(options),
        context_name,
        Vec::new(),
        options.scripting_enabled,
    )
    .one(StrTendril::from(input))
}

/// Parses `input` as a fragment directly into a shared arena, with the
/// element `context` as the context element (the `innerHTML` algorithm).
/// Returns a new detached `DocumentFragment` holding the parsed nodes.
pub fn parse_fragment_into(
    dom: &Rc<RefCell<Dom>>,
    input: &str,
    context: NodeId,
    scripting_enabled: bool,
) -> NodeId {
    parse_fragment_with_shadow(dom, input, context, scripting_enabled, false)
}

/// The explicit markup APIs can opt in to declarative roots.
pub fn parse_fragment_with_shadow(
    dom: &Rc<RefCell<Dom>>,
    input: &str,
    context: NodeId,
    scripting_enabled: bool,
    declarative: bool,
) -> NodeId {
    parse_fragment_classified(dom, input, context, scripting_enabled, declarative).0
}

/// Also report whether the entire fragment consisted of plain HTML
/// grouping and formatting elements, inert attributes and text. No
/// script, custom element, form, template or shadow hook can be present.
pub fn parse_fragment_classified(
    dom: &Rc<RefCell<Dom>>,
    input: &str,
    context: NodeId,
    scripting_enabled: bool,
    declarative: bool,
) -> (NodeId, bool) {
    if !declarative && let Some(root) = simple::parse(&mut dom.borrow_mut(), input, context) {
        return (root, true);
    }
    (
        parse_fragment_full(dom, input, context, scripting_enabled, declarative),
        false,
    )
}

/// Run the full tree builder when a caller has already rejected the
/// restricted fragment grammar.
pub fn parse_fragment_full(
    dom: &Rc<RefCell<Dom>>,
    input: &str,
    context: NodeId,
    scripting_enabled: bool,
    declarative: bool,
) -> NodeId {
    let (root, form) = {
        let mut d = dom.borrow_mut();
        let form = std::iter::once(context)
            .chain(d.ancestors(context))
            .find(|&n| d.is_html_element(n, "form"));
        (d.create_fragment(FragmentKind::Plain), form)
    };
    let options = HtmlParseOptions {
        scripting_enabled,
        ..HtmlParseOptions::default()
    };
    let mut sink = Sink::scratch(dom.clone(), root);
    sink.declarative = declarative;
    let _ =
        parse_fragment_for_element(sink, parse_opts(&options), context, scripting_enabled, form)
            .one(StrTendril::from(input));

    // The tree builder put the nodes under a synthetic <html> root.
    let mut d = dom.borrow_mut();
    if let Some(html) = d.first_child(root) {
        d.reparent_children(html, root);
        d.remove_subtree(html);
    }
    root
}

/// Parses `input` as a complete HTML document into `document`, a document
/// created in the shared arena for the purpose (see
/// [`Dom::create_document`]). Scripts are parsed, not run.
pub fn parse_document_into(
    dom: &Rc<RefCell<Dom>>,
    document: NodeId,
    input: &str,
    options: &HtmlParseOptions,
) {
    parse_document_with_shadow(dom, document, input, options, options.scripting_enabled);
}

/// Parse a document with an explicit declarative root policy.
pub fn parse_document_with_shadow(
    dom: &Rc<RefCell<Dom>>,
    document: NodeId,
    input: &str,
    options: &HtmlParseOptions,
    declarative: bool,
) {
    let mut sink = Sink::for_document(dom.clone(), document);
    sink.declarative = declarative;
    let _ = parse_document(sink, parse_opts(options)).one(StrTendril::from(input));
    dom.borrow_mut().adopt_subtree(document, document);
}

/// Preserve namespace declarations as the XML tokenizer sees them, before
/// resolution consumes them. Other attributes still come from the XML
/// builder, so prefix resolution, decoding and error handling stay intact.
struct XmlEvents(xml5ever::tree_builder::XmlTreeBuilder<NodeId, Sink>);

impl xml5ever::tokenizer::TokenSink for XmlEvents {
    type Handle = NodeId;

    fn process_token(
        &self,
        token: xml5ever::tokenizer::Token,
    ) -> xml5ever::tokenizer::ProcessResult<NodeId> {
        use xml5ever::tokenizer::{EmptyTag, StartTag, Token};
        if let Token::Tag(tag) = &token
            && matches!(tag.kind, StartTag | EmptyTag)
            && let Some(saved) = &self.0.sink.xml_declarations
        {
            let mut attrs = saved.borrow_mut();
            attrs.clear();
            // xml5ever prepends each declaration while tokenizing. Reverse
            // just that subsequence to recover the declared order.
            for attr in tag.attrs.iter().rev() {
                if attr.name.prefix.as_deref() == Some("xmlns")
                    || (attr.name.prefix.is_none() && &*attr.name.local == "xmlns")
                {
                    let mut declaration = attr.clone();
                    declaration.name.ns = ns!(xmlns);
                    attrs.push(declaration);
                }
            }
        }
        self.0.process_token(token)
    }

    fn end(&self) {
        self.0.end();
    }
}

/// Parses `input` as XML into `document`, a document created in the shared
/// arena for the purpose. Returns the errors the parser reported; it is
/// lenient, and builds a tree whatever the input.
pub fn parse_xml_into(
    dom: &Rc<RefCell<Dom>>,
    document: NodeId,
    input: &str,
) -> Vec<Cow<'static, str>> {
    let mut sink = Sink::for_document(dom.clone(), document);
    use xml5ever::tokenizer::{Token, TokenSink, XmlTokenizer};
    sink.xml_declarations = Some(RefCell::new(Vec::new()));
    let tree = xml5ever::tree_builder::XmlTreeBuilder::new(sink, Default::default());
    let tokenizer = XmlTokenizer::new(XmlEvents(tree), Default::default());
    let buffer = BufferQueue::default();
    let feed = |text: &str| {
        buffer.push_back(StrTendril::from(text));
        while let TokenizerResult::Script(_) = tokenizer.feed(&buffer) {}
    };
    // xml5ever normally emits ordinary character tokens for CDATA. Use
    // XML token boundaries (including empty and adjacent sections), so
    // comments and processing instructions cannot masquerade as sections.
    // The same tree builder handles namespace and insertion state.
    let mut cursor = 0;
    if input.contains("<![CDATA[") {
        for token in xmlparser::Tokenizer::from(input).map_while(Result::ok) {
            let xmlparser::Token::Cdata { text, span } = token else {
                continue;
            };
            feed(&input[cursor..span.start()]);
            let builder = &tokenizer.sink.0;
            let value = text.as_str().replace("\r\n", "\n").replace('\r', "\n");
            builder.sink.xml_cdata.set(true);
            let _ = builder.process_token(Token::Characters(StrTendril::from(value.as_str())));
            builder.sink.xml_cdata.set(false);
            cursor = span.end();
        }
    }
    feed(&input[cursor..]);
    tokenizer.end();
    let result = tokenizer.sink.0.sink.finish();
    dom.borrow_mut().adopt_subtree(document, document);
    result.errors
}

/// Text waiting to be parsed at the insertion point (`document.write`).
pub struct WriteQueue(BufferQueue);

impl WriteQueue {
    pub fn new(text: &str) -> Self {
        let queue = BufferQueue::default();
        if !text.is_empty() {
            queue.push_back(StrTendril::from(text));
        }
        Self(queue)
    }
}

/// A document parse that pauses whenever a script is ready to run.
///
/// The caller owns the loop: [`HtmlStream::push`] source text, then call
/// [`HtmlStream::pump`] until it returns `None`, executing each returned
/// `<script>` element in between. Scripts may mutate the shared arena freely
/// while the stream is paused.
pub struct HtmlStream {
    tokenizer: Tokenizer<TreeBuilder<NodeId, Sink>>,
    input: BufferQueue,
    finished: Cell<bool>,
    started: Cell<bool>,
}

impl HtmlStream {
    pub fn new(dom: Rc<RefCell<Dom>>, options: &HtmlParseOptions) -> Self {
        let document = dom.borrow().document();
        Self::for_document(dom, document, options)
    }

    /// Start an incremental HTML parser for a document in a shared arena.
    pub fn for_document(
        dom: Rc<RefCell<Dom>>,
        document: NodeId,
        options: &HtmlParseOptions,
    ) -> Self {
        let opts = parse_opts(options);
        let tree_builder = TreeBuilder::new(Sink::for_document(dom, document), opts.tree_builder);
        Self {
            tokenizer: Tokenizer::new(tree_builder, opts.tokenizer),
            input: BufferQueue::default(),
            finished: Cell::new(false),
            started: Cell::new(false),
        }
    }

    /// Appends source text (from the network).
    pub fn push(&self, text: &str) {
        if !text.is_empty() {
            // Count a bounded prefix for a conservative node estimate.
            // Text-heavy responses should not reserve an arena by byte size.
            if text.len() >= 2048 {
                let tags = text.as_bytes()[..text.len().min(65536)]
                    .split(|&b| b == b'<')
                    .take(4096)
                    .count();
                if tags >= 64
                    && let Ok(mut dom) = self.tokenizer.sink.sink.dom.try_borrow_mut()
                {
                    dom.reserve_nodes(tags);
                }
            }
            self.input.push_back(StrTendril::from(text));
        }
    }

    /// Parses buffered input until a `<script>` element is complete (returned
    /// so the caller can run it) or the input is exhausted (`None`).
    pub fn pump(&self) -> Option<NodeId> {
        if !self.started.replace(true)
            && !self.finished.get()
            && let Some(source) = self.input.pop_front()
        {
            let sink = &self.tokenizer.sink.sink;
            if source.len() >= 1024
                && self.input.is_empty()
                && sink.dom.borrow().document() == sink.document
                && sink.dom.borrow().first_child(sink.document).is_none()
                && let Some(run) = simple::document_run(&source)
            {
                let prefix = BufferQueue::default();
                prefix.push_back(StrTendril::from(run.prefix));
                let script = self.feed(&prefix);
                debug_assert!(script.is_none());
                let mut dom = sink.dom.borrow_mut();
                let html = dom.last_child(sink.document).expect("parsed html");
                let body = dom.last_child(html).expect("parsed body");
                let parent = if run.container == "body" {
                    body
                } else {
                    dom.last_child(body).expect("parsed container")
                };
                debug_assert!(dom.is_html_element(parent, run.container));
                run.siblings
                    .build(&mut dom, parent, simple::Build::Document);
                self.input.push_front(StrTendril::from(run.suffix));
            } else {
                self.input.push_front(source);
            }
        }
        self.feed(&self.input)
    }

    /// Like [`HtmlStream::pump`], for text inserted by `document.write`: it
    /// is tokenized ahead of the remaining network input.
    pub fn pump_write(&self, queue: &WriteQueue) -> Option<NodeId> {
        self.started.set(true);
        self.feed(&queue.0)
    }

    fn feed(&self, queue: &BufferQueue) -> Option<NodeId> {
        if self.finished.get() {
            return None;
        }
        loop {
            match self.tokenizer.feed(queue) {
                TokenizerResult::Script(node) => return Some(node),
                TokenizerResult::Done => return None,
                // A `<meta charset>`: the input was decoded before it got
                // here, so there is nothing to switch.
                TokenizerResult::EncodingIndicator(_) => {}
            }
        }
    }

    /// Signals the end of the input.
    pub fn finish(&self) {
        if !self.finished.replace(true) {
            self.tokenizer.end();
        }
    }

    pub fn is_finished(&self) -> bool {
        self.finished.get()
    }

    /// The source line of the token being processed (1-based).
    pub fn current_line(&self) -> u64 {
        self.tokenizer.sink.sink.current_line()
    }

    pub fn take_errors(&self) -> Vec<Cow<'static, str>> {
        self.tokenizer.sink.sink.take_errors()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serialize::{html5lib_dump, to_html};

    #[test]
    fn document_batch_matches_streaming_parse_and_continues_into_scripts() {
        let rows = "<p data-id='7'>text <strong>café</strong></p>".repeat(60);
        let head =
            "<!doctype html><meta charset=utf-8><title>Doc</title>\n<style>p{margin:0}</style>";
        for container in ["body", "div", "main"] {
            let source = format!(
                "{head}<{container}>{rows}</{container}>\n<script>1</script><aside>late</aside>"
            );
            assert!(simple::document_run(&source).is_some());
            let parse = |batch| {
                let dom = Rc::new(RefCell::new(Dom::new()));
                let stream = HtmlStream::new(dom.clone(), &HtmlParseOptions::default());
                dom.borrow_mut().log_changes(true);
                if batch {
                    stream.push(&source);
                } else {
                    stream.push(head);
                    assert!(stream.pump().is_none());
                    stream.push(&source[head.len()..]);
                }
                let script = stream.pump().expect("script");
                let line = stream.current_line();
                assert!(stream.pump().is_none());
                stream.finish();
                let mut d = dom.borrow_mut();
                (
                    to_html(&d, d.document(), true),
                    d.take_changes(),
                    d.version(),
                    script,
                    line,
                    stream.take_errors(),
                )
            };
            assert_eq!(parse(true), parse(false));
        }
    }

    #[test]
    fn document_batch_refuses_recovery_and_observable_tokenizer_state() {
        for content in [
            "<p><div>broken</div></p>",
            "<p>&amp;</p>",
            "<div>\n</div>",
            "<p>ok</p><script>0</script>",
            "<p>   </p>",
            "<span is='x-y'>z</span>",
        ] {
            let input = format!("<!doctype html><main>{}</main>", content.repeat(160));
            assert!(simple::document_run(&input).is_none(), "{content}");
        }
    }

    #[test]
    fn explicit_option_end_tag_clones_into_selectedcontent() {
        // html5ever only runs the hook on an explicit </option>; implicitly
        // closed options are an upstream gap (see tests/tree-construction-expectations.txt).
        let r = parse(
            "<select><button><selectedcontent></selectedcontent></button><option>X<i>i</i></option><option selected>Y</option></select>",
        );
        let dom = &r.dom;
        let sc = dom
            .descendants(dom.document())
            .find(|&n| dom.is_html_element(n, "selectedcontent"))
            .unwrap();
        assert_eq!(dom.text_content(sc), "Y");
        assert_eq!(to_html(dom, sc, true), "Y");
    }

    #[test]
    fn parses_fragments_in_context() {
        let r = parse_html_fragment("<td>x", "tr", &HtmlParseOptions::default());
        let root = r.dom.first_child(r.dom.document()).unwrap();
        assert_eq!(html5lib_dump(&r.dom, root), "| <td>\n|   \"x\"\n");
    }

    fn parse(s: &str) -> ParseResult {
        parse_html(s, &HtmlParseOptions::default())
    }

    #[test]
    fn builds_a_simple_tree() {
        let r = parse("<!DOCTYPE html><p class=a>Hello <b>world</b></p>");
        let dump = html5lib_dump(&r.dom, r.dom.document());
        assert_eq!(
            dump,
            "| <!DOCTYPE html>\n\
             | <html>\n\
             |   <head>\n\
             |   <body>\n\
             |     <p>\n\
             |       class=\"a\"\n\
             |       \"Hello \"\n\
             |       <b>\n\
             |         \"world\"\n"
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.dom.quirks_mode(), QuirksMode::NoQuirks);
    }

    #[test]
    fn missing_doctype_triggers_quirks_mode() {
        let r = parse("<p>x");
        assert_eq!(r.dom.quirks_mode(), QuirksMode::Quirks);
        assert!(!r.errors.is_empty());
    }

    #[test]
    fn adjacent_text_is_merged_and_foster_parenting_works() {
        let r = parse("<table>a<tr>b</table>");
        let dump = html5lib_dump(&r.dom, r.dom.document());
        assert_eq!(
            dump,
            "| <html>\n\
             |   <head>\n\
             |   <body>\n\
             |     \"ab\"\n\
             |     <table>\n\
             |       <tbody>\n\
             |         <tr>\n"
        );
    }

    #[test]
    fn template_contents_live_in_a_fragment() {
        let r = parse("<template><p>t</p></template>");
        let dom = &r.dom;
        let tpl = dom
            .descendants(dom.document())
            .find(|&n| dom.is_html_element(n, "template"))
            .unwrap();
        assert_eq!(dom.children(tpl).count(), 0);
        let contents = dom.element(tpl).unwrap().template_contents.unwrap();
        assert!(matches!(
            dom.kind(contents),
            NodeKind::DocumentFragment(FragmentKind::TemplateContents { .. })
        ));
        assert_eq!(dom.text_content(contents), "t");
        assert_eq!(to_html(dom, tpl, false), "<template><p>t</p></template>");
    }

    #[test]
    fn serializes_back_to_html() {
        let r = parse("<!DOCTYPE html><p class=a>Hello <b>world</b><br></p>");
        assert_eq!(
            to_html(&r.dom, r.dom.document(), true),
            "<!DOCTYPE html><html><head></head><body><p class=\"a\">Hello <b>world</b><br></p></body></html>"
        );
    }

    #[test]
    fn bytes_are_decoded_lossily() {
        let r = parse_html_bytes(b"<p>caf\xc3\xa9 \xff</p>", &HtmlParseOptions::default());
        let body = r
            .dom
            .descendants(r.dom.document())
            .find(|&n| r.dom.is_html_element(n, "p"))
            .unwrap();
        assert_eq!(r.dom.text_content(body), "café \u{FFFD}");
    }

    #[test]
    fn stream_pauses_at_scripts_and_accepts_written_text() {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let stream = HtmlStream::new(dom.clone(), &HtmlParseOptions::default());
        stream.push("<!DOCTYPE html><p>a</p><script>one()</scr");
        assert_eq!(stream.pump(), None, "the script is not complete yet");
        stream.push("ipt><p>b</p><script>two()</script><p>c</p>");

        let first = stream.pump().expect("first script");
        assert_eq!(dom.borrow().text_content(first), "one()");
        // Paused right after </script>: the following markup is not in the tree yet.
        let count = |local: &str| {
            let d = dom.borrow();
            d.descendants(d.document())
                .filter(|&n| d.is_html_element(n, local))
                .count()
        };
        assert_eq!(count("p"), 1);

        // document.write: text goes in ahead of the remaining input, and may
        // itself contain a script.
        let written = WriteQueue::new("<i>w</i><script>inner()</script><b>x</b>");
        let inner = stream.pump_write(&written).expect("written script");
        assert_eq!(dom.borrow().text_content(inner), "inner()");
        assert_eq!(stream.pump_write(&written), None);
        assert_eq!(count("b"), 1);
        assert_eq!(count("p"), 1);

        let second = stream.pump().expect("second script");
        assert_eq!(dom.borrow().text_content(second), "two()");
        assert_eq!(stream.pump(), None);
        stream.finish();
        assert!(stream.is_finished());

        let d = dom.borrow();
        let body = d
            .descendants(d.document())
            .find(|&n| d.is_html_element(n, "body"))
            .unwrap();
        assert_eq!(
            to_html(&d, body, true),
            "<p>a</p><script>one()</script><i>w</i><script>inner()</script><b>x</b><p>b</p><script>two()</script><p>c</p>"
        );
    }

    #[test]
    fn fragments_parse_into_a_shared_arena() {
        let dom = Rc::new(RefCell::new(
            parse("<table><tbody id=t></tbody></table><div id=d></div>").dom,
        ));
        let find = |id: &str| {
            let d = dom.borrow();
            d.descendants(d.document())
                .find(|&n| d.attr(n, "id") == Some(id))
                .unwrap()
        };
        let (tbody, div) = (find("t"), find("d"));
        let before = dom.borrow().len();

        let rows = parse_fragment_into(&dom, "<tr><td>1</td></tr><tr><td>2</td></tr>", tbody, true);
        {
            let d = dom.borrow();
            assert!(matches!(
                d.kind(rows),
                NodeKind::DocumentFragment(FragmentKind::Plain)
            ));
            assert_eq!(d.parent(rows), None);
            assert_eq!(
                to_html(&d, rows, true),
                "<tr><td>1</td></tr><tr><td>2</td></tr>"
            );
            // Only the fragment and the parsed nodes were added.
            assert_eq!(d.len(), before + 1 + 6);
            // The document itself is untouched.
            assert_eq!(d.child_elements(d.document()).count(), 1);
        }

        // In a div context, table rows are not allowed and collapse to text.
        let text = parse_fragment_into(&dom, "<tr><td>x</td></tr><b>y</b>", div, true);
        assert_eq!(to_html(&dom.borrow(), text, true), "x<b>y</b>");
    }
}

#[cfg(test)]
mod other_document_tests {
    use super::*;
    use crate::DocumentData;

    fn find(dom: &Dom, root: NodeId, local: &str) -> NodeId {
        dom.descendants(root)
            .find(|&n| dom.element(n).is_some_and(|e| &*e.name.local == local))
            .unwrap_or_else(|| panic!("no <{local}>"))
    }

    #[test]
    fn other_documents_live_in_the_same_arena() {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let main = dom.borrow().document();
        let (page, data) = {
            let mut d = dom.borrow_mut();
            let xml = DocumentData {
                is_xml: true,
                ..DocumentData::default()
            };
            (
                d.create_document(DocumentData::default()),
                d.create_document(xml),
            )
        };
        parse_document_into(
            &dom,
            page,
            "<title>t</title><p id=a>x</p><template><b></b></template>",
            &HtmlParseOptions::default(),
        );
        let errors = parse_xml_into(
            &dom,
            data,
            r#"<root xmlns:x="urn:x" a="1"><x:Item>t &amp; u<![CDATA[<c>]]></x:Item><empty/></root>"#,
        );
        assert!(errors.is_empty(), "{errors:?}");

        let mut d = dom.borrow_mut();
        // The arena's own document is untouched.
        assert!(!d.has_children(main));
        assert_eq!(d.quirks_mode(), QuirksMode::NoQuirks);
        assert_eq!(
            d.document_data_of(page).unwrap().quirks_mode,
            QuirksMode::Quirks
        );
        assert!(d.document_data_of(find(&d, page, "p")).is_none());

        // Nodes belong to the document they were parsed into.
        let p = find(&d, page, "p");
        assert_eq!(d.owner_document(p), page);
        assert_eq!(d.owner_document(page), page);
        assert!(d.in_document_tree(p) && !d.is_connected(p));
        let template = find(&d, page, "template");
        let contents = d.element(template).unwrap().template_contents.unwrap();
        assert_eq!(d.owner_document(contents), page);
        assert_eq!(d.owner_document(d.first_child(contents).unwrap()), page);

        let item = find(&d, data, "Item");
        assert_eq!(&*d.element(item).unwrap().name.ns, "urn:x");
        assert_eq!(d.text_content(item), "t & u<c>");
        assert_eq!(d.owner_document(item), data);
        assert_eq!(d.child_elements(find(&d, data, "root")).count(), 2);

        // A new node belongs to the arena's document until it is adopted.
        let fresh = d.create_html_element("i", Vec::new());
        assert_eq!(d.owner_document(fresh), main);
        assert!(!d.in_document_tree(fresh));
        d.append_child(p, fresh);
        d.adopt_subtree(fresh, page);
        assert_eq!(d.owner_document(fresh), page);

        // Clones belong where their originals do; a cloned document is its
        // own, with everything in it.
        let copy = d.clone_subtree(p);
        assert_eq!(d.owner_document(copy), page);
        assert_eq!(d.owner_document(d.last_child(copy).unwrap()), page);
        let twin = d.clone_subtree(page);
        assert_eq!(d.owner_document(twin), twin);
        assert_eq!(d.owner_document(find(&d, twin, "p")), twin);
    }

    #[test]
    fn the_xml_parser_reports_what_is_not_well_formed() {
        let parse = |input: &str| {
            let dom = Rc::new(RefCell::new(Dom::new()));
            let document = dom.borrow_mut().create_document(DocumentData::default());
            let errors = parse_xml_into(&dom, document, input);
            let has_root = dom.borrow().child_elements(document).next().is_some();
            (errors, has_root)
        };
        assert_eq!(parse("<a><b/></a>"), (Vec::new(), true));
        assert!(!parse("<a><b></a>").0.is_empty());
        assert!(!parse("<a></a><b></b>").0.is_empty());
        assert!(!parse("just text").1);
        assert!(!parse("").1);
    }
}

#[cfg(test)]
mod rendered_children_tests {
    use super::*;
    use crate::FragmentKind;

    #[test]
    fn declarative_shadow_roots_enable_slot_and_host_traversal() {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let document = dom.borrow().document();
        parse_document_with_shadow(
            &dom,
            document,
            "<div><template shadowrootmode=open><slot></slot></template><i>A</i></div>",
            &Default::default(),
            true,
        );
        let dom = dom.borrow();
        let light = dom
            .descendants(document)
            .find(|&n| dom.is_html_element(n, "i"))
            .unwrap();
        let slot = dom.assigned_slot(light).unwrap();
        let shadow = dom.containing_shadow_root(slot).unwrap();
        assert_eq!(dom.shadow_host(shadow), dom.parent(light));
        assert_eq!(dom.flat_parent(light), Some(slot));
        assert!(dom.is_connected(slot));
    }

    #[test]
    fn shadow_trees_are_rendered_with_their_slots_filled() {
        let r = parse_html(
            r#"<x-card id=card><b slot=title>T</b><i>body one</i><u>body two</u></x-card><p id=plain>p</p>"#,
            &Default::default(),
        );
        let mut dom = r.dom;
        let find = |dom: &Dom, local: &str| {
            dom.descendants(dom.document())
                .find(|&n| dom.element(n).is_some_and(|e| &*e.name.local == local))
                .unwrap()
        };
        let card = find(&dom, "x-card");
        let plain = find(&dom, "p");
        assert_eq!(
            dom.rendered_children(plain),
            dom.children(plain).collect::<Vec<_>>()
        );

        let shadow = dom.create_fragment(FragmentKind::ShadowRoot {
            host: card,
            open: true,
            delegates_focus: false,
            clonable: false,
            serializable: false,
            declarative: false,
            manual: false,
            defer_registry: false,
        });
        dom.element_mut(card).unwrap().shadow_root = Some(shadow);
        let heading = dom.create_html_element("h1", Vec::new());
        let title_slot = dom.create_html_element("slot", vec![crate::Attr::html("name", "title")]);
        let default_slot = dom.create_html_element("slot", Vec::new());
        let fallback = dom.create_text("nothing");
        let empty_slot = dom.create_html_element("slot", vec![crate::Attr::html("name", "none")]);
        dom.append_child(heading, title_slot);
        dom.append_child(shadow, heading);
        dom.append_child(shadow, default_slot);
        dom.append_child(empty_slot, fallback);
        dom.append_child(shadow, empty_slot);

        assert_eq!(
            dom.rendered_children(card),
            vec![heading, default_slot, empty_slot]
        );
        let b = find(&dom, "b");
        assert_eq!(dom.rendered_children(title_slot), vec![b]);
        let light: Vec<NodeId> = dom.children(card).filter(|&c| c != b).collect();
        assert_eq!(dom.rendered_children(default_slot), light);
        assert_eq!(dom.rendered_children(empty_slot), vec![fallback]);
    }
}
