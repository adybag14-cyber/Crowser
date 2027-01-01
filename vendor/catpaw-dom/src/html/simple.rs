//! Balanced grouping elements in a normal HTML fragment context.
//!
//! Validate the entire input before touching the arena. Inputs that need
//! character references, insertion-mode changes, custom element handling,
//! recovery, or namespace integration go through the normal tree builder.

use super::*;

enum Item<'a> {
    Start(&'a str, Vec<Attr>),
    Text(&'a str),
    End,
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

fn scan(mut input: &str) -> Option<(Vec<Item<'_>>, usize)> {
    if input.bytes().any(|b| matches!(b, b'&' | b'\r' | 0)) {
        return None;
    }
    let mut items = Vec::new();
    let mut nodes = 0;
    let mut open = Vec::new();
    while !input.is_empty() {
        let Some(tag) = input.strip_prefix('<') else {
            let end = input.find('<').unwrap_or(input.len());
            nodes += 1;
            items.push(Item::Text(&input[..end]));
            input = &input[end..];
            continue;
        };
        if let Some(close) = tag.strip_prefix('/') {
            let name = open.pop()?;
            input = close
                .strip_prefix(name)?
                .trim_start_matches(space)
                .strip_prefix('>')?;
            items.push(Item::End);
            continue;
        }
        let end = tag.find(|c| c == '>' || space(c))?;
        let name = &tag[..end];
        if !grouping(name) || open.len() >= 128 {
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
            attributes.push(Attr::html(key, value));
            input = tail;
        }
        open.push(name);
        nodes += 1;
        items.push(Item::Start(name, attributes));
    }
    open.is_empty().then_some((items, nodes))
}

pub(super) fn parse(dom: &mut Dom, source: &str, context: NodeId) -> Option<NodeId> {
    let element = dom.element(context)?;
    let name = &*element.name.local;
    if !element.is_html() || !(name == "body" || grouping(name)) {
        return None;
    }
    let (items, nodes) = scan(source)?;
    dom.reserve_nodes(nodes + 1);
    let root = dom.create_fragment(FragmentKind::Plain);
    let mut parent = root;
    for item in items {
        match item {
            Item::Start(local, attrs) => {
                let mut data = ElementData::new(
                    QualName::new(None, ns!(html), LocalName::from(local)),
                    attrs,
                );
                data.script_force_async = false;
                let child = dom.create(NodeKind::Element(data));
                note_parser_registry(dom, parent, child);
                dom.append_child(parent, child);
                parent = child;
            }
            Item::Text(text) => append_text(dom, parent, text),
            Item::End => parent = dom.parent(parent).expect("validated fragment"),
        }
    }
    debug_assert_eq!(parent, root);
    Some(root)
}
