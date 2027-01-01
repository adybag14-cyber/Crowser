//! CatPaw DOM: the node arena, tree operations, and the html5ever `TreeSink`.
//!
//! Design: every DOM node of an engine thread lives in one generational
//! `SlotMap`; the rest of the engine addresses nodes through [`NodeId`]
//! handles (see `docs/adr/0002-dom-arena-and-wrapper-liveness.md`). This crate
//! knows nothing about JavaScript, style, or layout; those crates layer their
//! own per-node data on top of the ids this crate hands out.

pub mod arena;
pub mod html;
pub mod language;
mod node_table;
pub use node_table::NodeTable;
pub mod serialize;
pub mod xpath;

pub use arena::{
    Attr, Attributes, Change, CustomElementState, DoctypeData, DocumentData, Dom, ElementData,
    FragmentKind, Node, NodeId, NodeKind, TreeChange,
};
pub use html::{
    HtmlParseOptions, HtmlStream, ParseResult, WriteQueue, parse_document_into,
    parse_fragment_into, parse_html, parse_html_bytes, parse_html_fragment, parse_xml_into,
};
pub use markup5ever::interface::QuirksMode;
pub use markup5ever::{LocalName, Namespace, Prefix, QualName, local_name, namespace_url, ns};
pub use serialize::{html5lib_dump, to_html};

/// <https://html.spec.whatwg.org/multipage/#rules-for-parsing-integers>
pub fn parse_integer(input: &str) -> Option<i64> {
    let s = input.trim_start_matches([' ', '\t', '\n', '\x0C', '\r']);
    let (negative, rest) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let digits = &rest[..end];
    if digits.is_empty() {
        return None;
    }
    // Saturate on overflow; callers range-check the result.
    let value = digits.parse::<i64>().unwrap_or(i64::MAX);
    Some(if negative { -value } else { value })
}

/// Canvas dimension attributes follow the reflected unsigned integer
/// rules for bitmap size, intrinsic size and presentational hints.
pub fn canvas_dimension(value: &str) -> Option<u32> {
    let v = parse_integer(value)?;
    (0..=i64::from(i32::MAX)).contains(&v).then_some(v as u32)
}
