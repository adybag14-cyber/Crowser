//! Balanced grouping and inline elements in a normal HTML fragment context.
//!
//! Validate the entire input before touching the arena. Inputs that need
//! character references, insertion-mode changes, custom element handling,
//! recovery, or namespace integration go through the normal tree builder.

use super::*;

const MAX_DEPTH: usize = 128;

// Store only nodes. The depth selects their parent directly during replay,
// so closing tags require neither a token nor an arena lookup.
enum Item<'a> {
    Start(usize, &'a str, Vec<Attr>),
    Text(usize, &'a str),
}

fn formatting(name: &str) -> bool {
    matches!(
        name,
        "b" | "i" | "strong" | "em" | "s" | "small" | "u" | "code"
    )
}

fn grouping(name: &str) -> bool {
    matches!(
        name,
        "div"
            | "span"
            | "main"
            | "article"
            | "aside"
            | "section"
            | "header"
            | "footer"
            | "nav"
            | "figure"
            | "figcaption"
            | "blockquote"
            | "address"
    )
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\t' | '\x0c')
}

fn scan(mut input: &str, paragraphs: bool) -> Option<Vec<Item<'_>>> {
    if input.bytes().any(|b| matches!(b, b'&' | b'\r' | 0)) {
        return None;
    }
    let mut items = Vec::with_capacity((input.len() / 7).min(8192));
    // Bounded, borrowed tag names. Small fragment assignments need no
    // separate heap allocation for the stack of open elements.
    let mut open = [""; MAX_DEPTH];
    let mut depth = 0usize;
    let mut active = 0;
    let mut paragraph = false;
    let mut formatted = [false; MAX_DEPTH];
    while !input.is_empty() {
        let Some(tag) = input.strip_prefix('<') else {
            let end = input.find('<').unwrap_or(input.len());
            items.push(Item::Text(depth, &input[..end]));
            input = &input[end..];
            continue;
        };
        if let Some(close) = tag.strip_prefix('/') {
            depth = depth.checked_sub(1)?;
            let name = open[depth];
            input = close
                .strip_prefix(name)?
                .trim_start_matches(space)
                .strip_prefix('>')?;
            active -= usize::from(formatted[depth]);
            if name == "p" {
                paragraph = false;
            }
            continue;
        }
        let end = tag
            .bytes()
            .position(|b| matches!(b, b'>' | b' ' | b'\n' | b'\t' | 12))?;
        let name = &tag[..end];
        // Formatting elements always close at the top of the stack.
        // Keep blocks out of their scope and never exceed the tree
        // builder's limit of three identical active formatting entries.
        let format = formatting(name);
        if format {
            active += 1;
            if active > 3 {
                return None;
            }
        } else if paragraphs && depth == 0 && name == "p" {
            paragraph = true;
        } else if !grouping(name) || ((paragraph || active != 0) && name != "span") {
            return None;
        }
        if depth >= MAX_DEPTH {
            return None;
        }
        input = &tag[end..];
        let mut attributes: Vec<Attr> = Vec::new();
        loop {
            let rest = input.trim_start_matches(space);
            if let Some(after) = rest.strip_prefix('>') {
                input = after;
                break;
            }
            // Keep both the number of duplicate-name checks and the
            // syntactic lookahead bounded for unusual attribute lists.
            if rest.len() == input.len() || attributes.len() >= 32 {
                return None;
            }
            let end =
                rest.find(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '-')?;
            let key = &rest[..end];
            if !(matches!(
                key,
                "class" | "id" | "title" | "role" | "lang" | "dir" | "tabindex"
            ) || key.starts_with("data-")
                || key.starts_with("aria-"))
                || attributes.iter().any(|a| &*a.name.local == key)
            {
                return None;
            }
            let val = rest[end..]
                .trim_start_matches(space)
                .strip_prefix('=')?
                .trim_start_matches(space);
            let quote = val.as_bytes().first().copied()?;
            if !matches!(quote, b'\'' | b'"') {
                return None;
            }
            let (value, tail) = val[1..].split_once(char::from(quote))?;
            if value.contains('<') {
                return None;
            }
            if attributes.is_empty() {
                attributes.reserve_exact(2);
            }
            attributes.push(Attr::html(key, value));
            input = tail;
        }
        items.push(Item::Start(depth, name, attributes));
        open[depth] = name;
        formatted[depth] = format;
        depth += 1;
    }
    (depth == 0).then_some(items)
}

#[derive(PartialEq)]
pub(super) enum Build {
    Fragment,
    Append,
    Document,
}

/// A balanced run between two tokenizer boundaries in an initial HTML
/// response. Let html5ever create the head, body and first complete block.
/// That block must contain non-space text so the frameset flag is already
/// cleared. No open formatting elements, pending text or line changes may
/// cross the skipped region. The suffix can contain arbitrary markup.
pub(super) struct DocumentRun<'a> {
    pub prefix: &'a str,
    pub siblings: PlainFragment<'a>,
    pub suffix: &'a str,
    pub container: &'a str,
}

pub(super) fn document_run(source: &str) -> Option<DocumentRun<'_>> {
    let mut rest = source.strip_prefix("<!doctype html>")?;
    loop {
        rest = rest.trim_start_matches(space);
        if let Some(tail) = rest.strip_prefix("<meta charset=") {
            let (encoding, tail) = tail.split_once('>')?;
            if !matches!(encoding, "utf-8" | "\"utf-8\"" | "'utf-8'") {
                return None;
            }
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("<title>") {
            rest = tail.split_once('<')?.1.strip_prefix("/title>")?;
        } else if let Some(tail) = rest.strip_prefix("<style>") {
            rest = tail.split_once('<')?.1.strip_prefix("/style>")?;
        } else {
            break;
        }
    }
    let (container, inside) = rest.strip_prefix('<')?.split_once('>')?;
    if container != "body" && (!grouping(container) || container == "span") {
        return None;
    }
    let (children, _) = inside.split_once(&format!("</{container}>"))?;
    if !(1024..=1024 * 1024).contains(&children.len()) || children.contains('\n') {
        return None;
    }
    let first = children
        .strip_prefix('<')?
        .split([' ', '>', '\t', '\x0c'])
        .next()?;
    if first != "p" && !grouping(first) {
        return None;
    }
    let end = children.find(&format!("</{first}>"))? + first.len() + 3;
    let (lead, siblings) = children.split_at(end);
    if !siblings.starts_with('<')
        || !scan(lead, true)?
            .iter()
            .any(|item| matches!(item, Item::Text(_, s) if !s.trim_matches(space).is_empty()))
    {
        return None;
    }
    let nodes = scan(siblings, true)?;
    if nodes.len() < 32 {
        return None;
    }
    let start = source.len() - inside.len() + end;
    Some(DocumentRun {
        prefix: &source[..start],
        siblings: PlainFragment(nodes),
        suffix: &source[start + siblings.len()..],
        container,
    })
}

/// A fully validated ordinary fragment. No arena changes occur on rejection.
pub struct PlainFragment<'a>(Vec<Item<'a>>);

pub fn plain_fragment<'a>(
    dom: &Dom,
    source: &'a str,
    context: NodeId,
) -> Option<PlainFragment<'a>> {
    let element = dom.element(context)?;
    let name = &*element.name.local;
    if !element.is_html() || !(name == "body" || grouping(name)) {
        return None;
    }
    scan(source, false).map(PlainFragment)
}

pub(super) fn parse(dom: &mut Dom, source: &str, context: NodeId) -> Option<NodeId> {
    let fragment = plain_fragment(dom, source, context)?;
    let root = dom.create_fragment(FragmentKind::Plain);
    fragment.build(dom, root, Build::Fragment);
    Some(root)
}

impl PlainFragment<'_> {
    /// The caller has already run removal steps and ruled out observers,
    /// registry, select and adoption hooks. Publish only top-level insertions.
    pub fn append_to(self, dom: &mut Dom, parent: NodeId) {
        self.build(dom, parent, Build::Append);
    }

    pub(super) fn build(self, dom: &mut Dom, parent: NodeId, mode: Build) {
        dom.reserve_nodes(self.0.len());
        let root = dom.root_of(parent);
        let mut parents = [parent; MAX_DEPTH + 1];
        for item in self.0 {
            let (depth, child) = match item {
                Item::Start(depth, local, attrs) => {
                    let name = match local {
                        "div" => markup5ever::local_name!("div"),
                        "span" => markup5ever::local_name!("span"),
                        "b" => markup5ever::local_name!("b"),
                        "i" => markup5ever::local_name!("i"),
                        _ => LocalName::from(local),
                    };
                    let mut data = ElementData::new(QualName::new(None, ns!(html), name), attrs);
                    data.script_force_async = false;
                    let child = dom.create_plain(NodeKind::Element(data));
                    parents[depth + 1] = child;
                    (depth, child)
                }
                Item::Text(depth, text) => (depth, dom.create_text(text)),
            };
            if mode == Build::Document || (depth == 0 && mode == Build::Append) {
                dom.append_child(parents[depth], child);
            } else {
                dom.append_fragment_child(parents[depth], child, root);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serialize::to_html;

    #[test]
    fn balanced_fragments_match_the_tree_builder() {
        let dom = Rc::new(RefCell::new(Dom::new()));
        let context = dom.borrow_mut().create_html_element("section", vec![]);
        for input in [
            "<div><b>0</b><span>Part 0</span><i>0</i></div>",
            "π<div class='row even' data-i=\"7\">Item 7</div>\t<div></div>終",
            "<strong><span lang='fr'>café <i>é</i></span></strong> <code>λ</code>",
            "<b><b><b>nested</b></b></b><em><u>tail</u></em>",
            "<aside aria-label='>'><div>abc</div></aside>\n",
        ] {
            let fast = parse(&mut dom.borrow_mut(), input, context).unwrap();
            // Declarative parsing always invokes html5ever. These inputs
            // cannot contain a declarative shadow root.
            let full = parse_fragment_with_shadow(&dom, input, context, true, true);
            let d = dom.borrow();
            assert_eq!(to_html(&d, fast, true), to_html(&d, full, true), "{input}");
            for id in d.descendants(fast) {
                assert_eq!(d.owner_document(id), d.document());
                assert_eq!(d.root_of(id), fast);
            }
        }
    }

    #[test]
    fn direct_build_publishes_roots_and_preserves_tree_ownership() {
        let mut dom = Dom::new();
        let document = dom.document();
        let parent = dom.create_html_element("div", vec![]);
        dom.append_child(document, parent);
        let start = dom.version();
        let plan = plain_fragment(&dom, "<div><b>one</b></div>two", parent).unwrap();
        assert_eq!(dom.version(), start);
        plan.append_to(&mut dom, parent);
        assert_eq!(dom.changes_since(start).unwrap().len(), 2);
        for node in dom.descendants(parent) {
            assert_eq!(dom.root_of(node), document);
            assert_eq!(dom.owner_document(node), document);
        }
        assert_eq!(dom.text_content(parent), "onetwo");
    }

    #[test]
    fn ambiguous_fragments_leave_the_arena_untouched() {
        let mut dom = Dom::new();
        let div = dom.create_html_element("div", vec![]);
        let table = dom.create_html_element("table", vec![]);
        let before = dom.len();
        for input in [
            "<div><b>x<i>y</b>z</i></div>",
            "<b><div></div></b>",
            "<b><b><b><b>x</b></b></b></b>",
            "<span title='a' title='b'></span>",
            "<div>ok</div><p>unclosed",
            "<b>one &amp; two</b>",
            "a\rb",
            "x\0",
            "<svg></svg>",
            "<my-item></my-item>",
            "<span is='x-item'></span>",
        ] {
            assert!(parse(&mut dom, input, div).is_none(), "{input}");
        }
        assert!(parse(&mut dom, "<b>x</b>", table).is_none());
        assert!(parse(&mut dom, &"<div>".repeat(MAX_DEPTH + 1), div).is_none());
        assert_eq!(dom.len(), before);
    }
}
