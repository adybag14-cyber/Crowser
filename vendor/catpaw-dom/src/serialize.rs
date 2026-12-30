//! Serialization: HTML output through html5ever's serializer, and the
//! html5lib "tree dump" format used by the tree-construction tests.

use std::fmt::Write as _;
use std::io;

use html5ever::serialize::{Serialize, SerializeOpts, Serializer, TraversalScope, serialize};
use markup5ever::{Namespace, ns};

use crate::arena::{Dom, ElementData, FragmentKind, NodeId, NodeKind};
use std::collections::HashMap;

/// A sparse view of SVG presentation at one instant. Only animation targets
/// need a private copy. Selectors, getAttribute and XMLSerializer keep using
/// the original element without recording mutations during playback.
#[derive(Default)]
pub struct SvgFrame {
    pub generation: u64,
    elements: HashMap<NodeId, (ElementData, Vec<&'static str>)>,
}

impl SvgFrame {
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }
    pub fn element<'a>(&'a self, dom: &'a Dom, id: NodeId) -> Option<&'a ElementData> {
        self.elements
            .get(&id)
            .map(|e| &e.0)
            .or_else(|| dom.element(id))
    }
    pub fn value(&self, id: NodeId, name: &str) -> Option<&str> {
        let (el, properties) = self.elements.get(&id)?;
        if properties.contains(&name) {
            el.attr(name)
        } else {
            None
        }
    }
    pub fn set(&mut self, dom: &Dom, id: NodeId, name: &'static str, value: String) {
        let Some(element) = dom.element(id) else {
            return;
        };
        let (el, names) = self
            .elements
            .entry(id)
            .or_insert_with(|| (element.clone(), Vec::new()));
        if !names.contains(&name) {
            names.push(name)
        }
        el.set_attr(
            crate::QualName::new(None, ns!(), crate::LocalName::from(name)),
            value,
        );
    }
}
#[derive(Clone, Copy)]
struct SvgPaint<'a> {
    style: &'a dyn Fn(NodeId) -> Option<String>,
    frame: Option<&'a SvgFrame>,
}

/// A node of a [`Dom`] viewed through html5ever's [`Serialize`] trait.
pub struct SerializableNode<'a> {
    pub dom: &'a Dom,
    pub id: NodeId,
}

impl Serialize for SerializableNode<'_> {
    fn serialize<S: Serializer>(
        &self,
        serializer: &mut S,
        traversal_scope: TraversalScope,
    ) -> io::Result<()> {
        serialize_node(self.dom, self.id, serializer, traversal_scope, None)
    }
}

fn serialize_children<S: Serializer>(
    dom: &Dom,
    parent: NodeId,
    s: &mut S,
    policy: Option<&ShadowMarkup<'_>>,
) -> io::Result<()> {
    for c in dom.children(parent) {
        serialize_node(dom, c, s, TraversalScope::IncludeNode, policy)?;
    }
    Ok(())
}

fn serialize_node<S: Serializer>(
    dom: &Dom,
    id: NodeId,
    s: &mut S,
    scope: TraversalScope,
    policy: Option<&ShadowMarkup<'_>>,
) -> io::Result<()> {
    let include_node = matches!(scope, TraversalScope::IncludeNode);
    match &dom.node(id).kind {
        NodeKind::Element(el) => {
            if include_node {
                s.start_elem(
                    el.name.clone(),
                    el.attrs.iter().map(|a| (&a.name, a.value.as_str())),
                )?;
            }
            // A template's children are its contents fragment.
            if let Some(options) = policy
                && let Some(root) = el.shadow_root
                && let NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
                    open,
                    delegates_focus,
                    serializable,
                    clonable,
                    defer_registry,
                    manual,
                    ..
                }) = dom.kind(root)
                && ((*serializable && options.serializable) || options.roots.contains(&root))
            {
                let template = markup5ever::QualName::new(None, ns!(html), "template".into());
                let mut attrs = vec![crate::Attr::html(
                    "shadowrootmode",
                    if *open { "open" } else { "closed" },
                )];
                for (key, present) in [
                    ("shadowrootdelegatesfocus", *delegates_focus),
                    ("shadowrootserializable", *serializable),
                    ("shadowrootslotassignment", *manual),
                    ("shadowrootclonable", *clonable),
                    ("shadowrootcustomelementregistry", *defer_registry),
                ] {
                    if present {
                        attrs.push(crate::Attr::html(
                            key,
                            if key == "shadowrootslotassignment" {
                                "manual"
                            } else {
                                ""
                            },
                        ));
                    }
                }
                s.start_elem(
                    template.clone(),
                    attrs.iter().map(|a| (&a.name, a.value.as_str())),
                )?;
                serialize_children(dom, root, s, policy)?;
                s.end_elem(template)?;
            }
            serialize_children(dom, el.template_contents.unwrap_or(id), s, policy)?;
            if include_node {
                s.end_elem(el.name.clone())?;
            }
            Ok(())
        }
        NodeKind::Document(_) | NodeKind::DocumentFragment(_) => {
            serialize_children(dom, id, s, policy)
        }
        NodeKind::Doctype(d) if include_node => s.write_doctype(&d.name),
        NodeKind::Text(t) if include_node => s.write_text(t),
        NodeKind::Comment(t) if include_node => s.write_comment(t),
        NodeKind::ProcessingInstruction { target, data } if include_node => {
            s.write_processing_instruction(target, data)
        }
        // ChildrenOnly on a childless node kind: nothing to emit.
        _ => Ok(()),
    }
}

struct ShadowMarkup<'a> {
    dom: &'a Dom,
    id: NodeId,
    serializable: bool,
    roots: &'a [NodeId],
}
impl Serialize for ShadowMarkup<'_> {
    fn serialize<S: Serializer>(
        &self,
        serializer: &mut S,
        scope: TraversalScope,
    ) -> io::Result<()> {
        serialize_node(self.dom, self.id, serializer, scope, Some(self))
    }
}

/// HTML serialization with explicitly selected or serializable shadow trees.
pub fn with_shadow(dom: &Dom, id: NodeId, serializable: bool, roots: &[NodeId]) -> String {
    if !serializable && roots.is_empty() {
        return to_html(dom, id, true);
    }
    let mut buf = Vec::new();
    let scope = TraversalScope::ChildrenOnly(dom.element(id).map(|e| e.name.clone()));
    serialize(
        &mut buf,
        &ShadowMarkup {
            dom,
            id,
            serializable,
            roots,
        },
        SerializeOpts {
            scripting_enabled: true,
            traversal_scope: scope,
            create_missing_parent: false,
        },
    )
    .expect("serializing into memory cannot fail");
    String::from_utf8(buf).expect("the HTML serializer emits UTF-8")
}

/// Serializes `id` to HTML. With `children_only`, the node's own start and
/// end tags are omitted (`innerHTML` semantics); otherwise `outerHTML`.
pub fn to_html(dom: &Dom, id: NodeId, children_only: bool) -> String {
    html_limited(dom, id, children_only, usize::MAX).expect("serializing into memory cannot fail")
}

/// Serialize to completion or reject an oversized result without first
/// building it in full. Count escaped bytes in the actual HTML stream.
pub fn html_limited(dom: &Dom, id: NodeId, children_only: bool, limit: usize) -> Option<String> {
    struct Capped {
        bytes: Vec<u8>,
        limit: usize,
    }
    impl io::Write for Capped {
        fn write(&mut self, source: &[u8]) -> io::Result<usize> {
            if source.len() > self.limit - self.bytes.len() {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            self.bytes.extend_from_slice(source);
            Ok(source.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let traversal_scope = if children_only {
        TraversalScope::ChildrenOnly(dom.element(id).map(|e| e.name.clone()))
    } else {
        TraversalScope::IncludeNode
    };
    let capacity = if id == dom.document() {
        (dom.len().min(32_768) * 16).min(limit)
    } else {
        0
    };
    let mut buf = Capped {
        bytes: Vec::with_capacity(capacity),
        limit,
    };
    serialize(
        &mut buf,
        &SerializableNode { dom, id },
        SerializeOpts {
            scripting_enabled: true,
            traversal_scope,
            create_missing_parent: false,
        },
    )
    .ok()?;
    Some(String::from_utf8(buf.bytes).expect("the HTML serializer emits UTF-8"))
}

fn element_ns_prefix(ns: &Namespace) -> &'static str {
    if *ns == ns!(svg) {
        "svg "
    } else if *ns == ns!(mathml) {
        "math "
    } else {
        ""
    }
}

fn attr_ns_prefix(ns: &Namespace) -> &'static str {
    if *ns == ns!(xlink) {
        "xlink "
    } else if *ns == ns!(xml) {
        "xml "
    } else if *ns == ns!(xmlns) {
        "xmlns "
    } else {
        ""
    }
}

/// Renders the children of `root` in the html5lib tree-construction format:
///
/// ```text
/// | <!DOCTYPE html>
/// | <html>
/// |   <head>
/// |   <body>
/// |     "text"
/// ```
pub fn html5lib_dump(dom: &Dom, root: NodeId) -> String {
    let mut out = String::new();
    dump_children(dom, root, 0, &mut out);
    out
}

fn dump_children(dom: &Dom, parent: NodeId, depth: usize, out: &mut String) {
    for c in dom.children(parent) {
        dump_node(dom, c, depth, out);
    }
}

fn dump_node(dom: &Dom, id: NodeId, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match &dom.node(id).kind {
        NodeKind::Doctype(d) => {
            let _ = write!(out, "| {indent}<!DOCTYPE {}", d.name);
            if !d.public_id.is_empty() || !d.system_id.is_empty() {
                let _ = write!(out, " \"{}\" \"{}\"", d.public_id, d.system_id);
            }
            out.push_str(">\n");
        }
        NodeKind::Element(el) => {
            let _ = writeln!(
                out,
                "| {indent}<{}{}>",
                element_ns_prefix(&el.name.ns),
                el.name.local
            );
            let mut attrs: Vec<(String, &str)> = el
                .attrs
                .iter()
                .map(|a| {
                    (
                        format!("{}{}", attr_ns_prefix(&a.name.ns), a.name.local),
                        a.value.as_str(),
                    )
                })
                .collect();
            attrs.sort();
            for (name, value) in attrs {
                let _ = writeln!(out, "| {indent}  {name}=\"{value}\"");
            }
            if let Some(contents) = el.template_contents {
                let _ = writeln!(out, "| {indent}  content");
                dump_children(dom, contents, depth + 2, out);
            }
            dump_children(dom, id, depth + 1, out);
        }
        NodeKind::Text(t) => {
            let _ = writeln!(out, "| {indent}\"{t}\"");
        }
        NodeKind::Comment(t) => {
            let _ = writeln!(out, "| {indent}<!-- {t} -->");
        }
        NodeKind::ProcessingInstruction { target, data } => {
            let _ = writeln!(out, "| {indent}<?{target} {data}>");
        }
        NodeKind::Document(_) | NodeKind::DocumentFragment(_) => {
            dump_children(dom, id, depth, out);
        }
    }
}

// ------------------------------------------------------------------ XML

/// The HTML void elements, which the XML serialization writes as `<br />`.
const VOID_ELEMENTS: [&str; 16] = [
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input",
    "keygen", "link", "meta", "param", "source",
];

fn escape_xml(text: &str, attribute: bool) -> std::borrow::Cow<'_, str> {
    let Some(first) = text.bytes().position(|c| {
        matches!(c, b'&' | b'<' | b'>') || (attribute && matches!(c, b'"' | b'\t' | b'\n' | b'\r'))
    }) else {
        return std::borrow::Cow::Borrowed(text);
    };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..first]);
    for c in text[first..].chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' if attribute => out.push_str("&#9;"),
            '\n' if attribute => out.push_str("&#xA;"),
            '\r' if attribute => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
    std::borrow::Cow::Owned(out)
}

/// The XML serialization of a node, as `XMLSerializer.serializeToString()`
/// and `outerHTML` on XML documents give it
/// (<https://w3c.github.io/DOM-Parsing/#xml-serialization>), without the
/// well-formedness checks: HTML elements come out as XHTML, with the
/// namespace declared where it changes from the parent's.
pub fn to_xml(dom: &Dom, id: NodeId) -> String {
    let mut out = String::new();
    write_xml(dom, id, &mut Vec::new(), None, None, &mut out);
    out
}

/// Serialize an inline SVG with its CSS viewport for the standalone
/// renderer. The DOM and public XMLSerializer retain the author attributes.
pub fn svg_image(dom: &Dom, id: NodeId, width: f32, height: f32) -> String {
    svg_image_with_style(dom, id, width, height, &|_| None)
}

/// Apply resolved presentation properties only to the private paint copy.
pub fn svg_image_with_style(
    dom: &Dom,
    id: NodeId,
    width: f32,
    height: f32,
    style: &dyn Fn(NodeId) -> Option<String>,
) -> String {
    svg_image_at(dom, id, width, height, style, None)
}

pub fn svg_image_at(
    dom: &Dom,
    id: NodeId,
    width: f32,
    height: f32,
    style: &dyn Fn(NodeId) -> Option<String>,
    frame: Option<&SvgFrame>,
) -> String {
    let mut out = String::new();
    write_xml(
        dom,
        id,
        &mut Vec::new(),
        Some((width, height)),
        Some(SvgPaint { style, frame }),
        &mut out,
    );
    out
}

fn write_xml(
    dom: &Dom,
    id: NodeId,
    bindings: &mut Vec<(String, Namespace)>,
    viewport: Option<(f32, f32)>,
    resolved: Option<SvgPaint<'_>>,
    out: &mut String,
) {
    match dom.kind(id) {
        NodeKind::Document(_) | NodeKind::DocumentFragment(_) => {
            for child in dom.children(id) {
                write_xml(dom, child, bindings, None, resolved, out);
            }
        }
        NodeKind::Doctype(d) => {
            out.push_str("<!DOCTYPE ");
            out.push_str(&d.name);
            if !d.public_id.is_empty() {
                let _ = write!(out, " PUBLIC \"{}\"", d.public_id);
                if !d.system_id.is_empty() {
                    let _ = write!(out, " \"{}\"", d.system_id);
                }
            } else if !d.system_id.is_empty() {
                let _ = write!(out, " SYSTEM \"{}\"", d.system_id);
            }
            out.push('>');
        }
        NodeKind::Text(t) if dom.node(id).cdata => {
            let _ = write!(out, "<![CDATA[{t}]]>");
        }
        NodeKind::Text(t) => out.push_str(&escape_xml(t, false)),
        NodeKind::Comment(t) => {
            let _ = write!(out, "<!--{t}-->");
        }
        NodeKind::ProcessingInstruction { target, data } => {
            let _ = write!(out, "<?{target} {data}?>");
        }
        NodeKind::Element(el) => {
            let el = resolved
                .and_then(|r| r.frame)
                .and_then(|f| f.element(dom, id))
                .unwrap_or(el);
            let name = match &el.name.prefix {
                Some(p) => format!("{p}:{}", el.name.local),
                None => el.name.local.to_string(),
            };
            out.push('<');
            out.push_str(&name);
            // A detached subtree may inherit its namespace bindings from
            // ancestors outside the serialization. Record declarations in
            // scope, restoring them before visiting the next sibling.
            let scope = bindings.len();
            for attr in &el.attrs {
                if attr.name.ns == ns!(xmlns) {
                    let prefix = if &*attr.name.local == "xmlns" {
                        String::new()
                    } else {
                        attr.name.local.to_string()
                    };
                    bindings.push((prefix, Namespace::from(&*attr.value)));
                }
            }
            let mut bind = |prefix: &str, namespace: &Namespace| {
                if prefix == "xml" || prefix == "xmlns" {
                    return;
                }
                let prev = bindings.iter().rev().find(|(p, _)| p == prefix);
                if prev.is_some_and(|(_, ns)| ns == namespace)
                    || (prev.is_none() && prefix.is_empty() && *namespace == ns!())
                {
                    return;
                }
                if prefix.is_empty() {
                    let _ = write!(out, " xmlns=\"{}\"", escape_xml(namespace, true));
                } else {
                    let _ = write!(out, " xmlns:{prefix}=\"{}\"", escape_xml(namespace, true));
                }
                bindings.push((prefix.to_string(), namespace.clone()));
            };
            bind(el.name.prefix.as_deref().unwrap_or(""), &el.name.ns);
            for attr in &el.attrs {
                if attr.name.ns == ns!(xlink) {
                    bind("xlink", &attr.name.ns);
                } else if attr.name.ns != ns!(xmlns)
                    && let Some(prefix) = &attr.name.prefix
                {
                    bind(prefix, &attr.name.ns);
                }
            }
            if let Some((w, h)) = viewport {
                let _ = write!(out, " width=\"{w}\" height=\"{h}\"");
            }
            let extra = resolved.and_then(|resolve| (resolve.style)(id));
            if let Some(css) = extra.as_deref() {
                let author = el.attr("style").unwrap_or("").trim().trim_end_matches(';');
                // Standalone SVG style parsers can terminate the declaration
                // list at an empty declaration.
                let sep = if author.is_empty() { "" } else { ";" };
                let _ = write!(
                    out,
                    " style=\"{}{sep}{}\"",
                    escape_xml(author, true),
                    escape_xml(css, true)
                );
            }
            for attr in &el.attrs {
                if extra.is_some()
                    && attr.name.ns == ns!()
                    && matches!(
                        &*attr.name.local,
                        "style" | "transform" | "transform-origin"
                    )
                {
                    continue;
                }
                if viewport.is_some()
                    && attr.name.ns == ns!()
                    && matches!(&*attr.name.local, "width" | "height")
                {
                    continue;
                }
                let attr_name = if attr.name.ns == ns!(xml) {
                    format!("xml:{}", attr.name.local)
                } else if attr.name.ns == ns!(xmlns) {
                    if &*attr.name.local == "xmlns" {
                        "xmlns".to_string()
                    } else {
                        format!("xmlns:{}", attr.name.local)
                    }
                } else if attr.name.ns == ns!(xlink) {
                    format!("xlink:{}", attr.name.local)
                } else {
                    match &attr.name.prefix {
                        Some(p) => format!("{p}:{}", attr.name.local),
                        None => attr.name.local.to_string(),
                    }
                };
                let _ = write!(out, " {attr_name}=\"{}\"", escape_xml(&attr.value, true));
            }
            let is_html = el.name.ns == ns!(html);
            let children: Vec<NodeId> = dom.children(id).collect();
            let template = el.template_contents;
            if children.is_empty() && template.is_none() {
                if is_html && VOID_ELEMENTS.contains(&&*el.name.local) {
                    out.push_str(" />");
                } else if is_html {
                    let _ = write!(out, "></{name}>");
                } else {
                    out.push_str("/>");
                }
                bindings.truncate(scope);
                return;
            }
            out.push('>');
            match template {
                Some(contents) => write_xml(dom, contents, bindings, None, resolved, out),
                None => {
                    for child in children {
                        write_xml(dom, child, bindings, None, resolved, out);
                    }
                }
            }
            let _ = write!(out, "</{name}>");
            bindings.truncate(scope);
        }
    }
}

#[cfg(test)]
mod xml_tests {
    use super::*;
    use crate::html::{HtmlParseOptions, parse_html};

    #[test]
    fn capped_output_counts_escaped_and_unicode_bytes_without_truncation() {
        let dom = parse_html(
            r#"<!doctype html><main title="α &amp; Ω">abc &amp; 🦀</main>"#,
            &HtmlParseOptions::default(),
        )
        .dom;
        let main = dom
            .descendants(dom.document())
            .find(|&n| dom.is_html_element(n, "main"))
            .unwrap();
        for children in [true, false] {
            let output = to_html(&dom, main, children);
            assert_eq!(
                html_limited(&dom, main, children, output.len()),
                Some(output.clone())
            );
            assert!(html_limited(&dom, main, children, output.len() - 1).is_none());
            assert!(html_limited(&dom, main, children, 0).is_none());
        }
        assert_eq!(escape_xml("🍏é <&>\t", false), "🍏é &lt;&amp;&gt;\t");
        assert!(matches!(
            escape_xml("🦀abc", true),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn serialises_html_as_xhtml() {
        let dom = parse_html(
            "<!DOCTYPE html><p class=\"a&b\">x<br>&lt;y<svg><rect/></svg><!--c--><template><i></i></template></p>",
            &HtmlParseOptions::default(),
        )
        .dom;
        let body = dom
            .descendants(dom.document())
            .find(|&n| dom.element(n).is_some_and(|el| &*el.name.local == "body"))
            .unwrap();
        let p = dom.children(body).next().unwrap();
        assert_eq!(
            to_xml(&dom, p),
            "<p xmlns=\"http://www.w3.org/1999/xhtml\" class=\"a&amp;b\">x<br />&lt;y<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg><!--c--><template><i></i></template></p>"
        );
        assert!(to_xml(&dom, dom.document()).starts_with(
            "<!DOCTYPE html><html xmlns=\"http://www.w3.org/1999/xhtml\"><head></head><body>"
        ));
    }
}
