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

fn scan(mut input: &str) -> Option<Vec<Item<'_>>> {
    if input.bytes().any(|b| matches!(b, b'&' | b'\r' | 0)) {
        return None;
    }
    let mut items = Vec::with_capacity((input.len() / 7).min(8192));
    let mut open = Vec::new();
    let mut active = 0;
    while !input.is_empty() {
        let Some(tag) = input.strip_prefix('<') else {
            let end = input.find('<').unwrap_or(input.len());
            items.push(Item::Text(open.len(), &input[..end]));
            input = &input[end..];
            continue;
        };
        if let Some(close) = tag.strip_prefix('/') {
            let name = open.pop()?;
            input = close
                .strip_prefix(name)?
                .trim_start_matches(space)
                .strip_prefix('>')?;
            active -= usize::from(formatting(name));
            continue;
        }
        let end = tag
            .bytes()
            .position(|b| matches!(b, b'>' | b' ' | b'\n' | b'\t' | 12))?;
        let name = &tag[..end];
        // Formatting elements always close at the top of the stack.
        // Keep blocks out of their scope and never exceed the tree
        // builder's limit of three identical active formatting entries.
        if formatting(name) {
            active += 1;
            if active > 3 {
                return None;
            }
        } else if !grouping(name) || (active != 0 && name != "span") {
            return None;
        }
        if open.len() >= MAX_DEPTH {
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
        items.push(Item::Start(open.len(), name, attributes));
        open.push(name);
    }
    open.is_empty().then_some(items)
}

pub(super) fn parse(dom: &mut Dom, source: &str, context: NodeId) -> Option<NodeId> {
    let element = dom.element(context)?;
    let name = &*element.name.local;
    if !element.is_html() || !(name == "body" || grouping(name)) {
        return None;
    }
    let items = scan(source)?;
    dom.reserve_nodes(items.len() + 1);
    let root = dom.create_fragment(FragmentKind::Plain);
    // All nodes, including the plain fragment, are new in this document.
    // No accepted attribute can set a deferred custom element registry.
    // Text runs are maximal, so there is no adjacent text to coalesce.
    let mut parents = [root; MAX_DEPTH + 1];
    for item in items {
        match item {
            Item::Start(depth, local, attrs) => {
                let mut data = ElementData::new(
                    QualName::new(None, ns!(html), LocalName::from(local)),
                    attrs,
                );
                data.script_force_async = false;
                let child = dom.create(NodeKind::Element(data));
                dom.append_fragment_child(parents[depth], child, root);
                parents[depth + 1] = child;
            }
            Item::Text(depth, text) => {
                let child = dom.create_text(text);
                dom.append_fragment_child(parents[depth], child, root);
            }
        }
    }
    Some(root)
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
