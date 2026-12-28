//! Resolve each named highlight in an independent cascade so that names
//! never bleed into each other or into the public document stylesheet.
//! The CSS selector parser continues to own specificity, scope and media.
use super::{collect_sheets, media};
use crate::PageState;
use catpaw_dom::{Dom, NodeId};
use catpaw_layout::LayoutTree;
use catpaw_paint::TextHighlight;
use catpaw_style::{Pseudo, StyleEngine};
use cssparser::{Parser, Token};
use std::collections::HashMap;

enum Target {
    Selection,
    Universal,
    Named(String),
}

fn target(input: &mut Parser<'_>) -> Result<Target, ()> {
    for _ in 0..2 {
        if !matches!(
            input.next_including_whitespace_and_comments(),
            Ok(Token::Colon)
        ) {
            return Err(());
        }
    }
    match input.next().map_err(|_| ())? {
        Token::Ident(v) if v.eq_ignore_ascii_case("selection") => Ok(Target::Selection),
        Token::Function(v) if v.eq_ignore_ascii_case("highlight") => input
            .parse_nested_block::<_, _, ()>(|i| {
                if i.try_parse(|p| p.expect_delim('*')).is_ok() {
                    return Ok(Target::Universal);
                }
                let name = i.expect_ident_cloned()?;
                if [
                    "inherit",
                    "unset",
                    "initial",
                    "revert",
                    "revert-layer",
                    "default",
                ]
                .iter()
                .any(|s| name.eq_ignore_ascii_case(s))
                {
                    return Err(cssparser::ParseError::custom(()));
                }
                Ok(Target::Named(name.to_string()))
            })
            .map_err(|_| ()),
        _ => Err(()),
    }
}

pub(crate) fn name(value: &str) -> Option<String> {
    let mut input = Parser::new(value);
    if let Target::Named(name) = target(&mut input).ok()?
        && input.is_exhausted()
    {
        Some(name)
    } else {
        None
    }
}

fn rules(css: &str, name: Option<&str>) -> String {
    // Tokenization preserves escaped identifiers, strings, nested groups and
    // comments. Use the style system's eager highlight slot for this pass.
    fn visit(
        input: &mut Parser<'_>,
        name: Option<&str>,
        edits: &mut Vec<(usize, usize, bool)>,
        depth: u8,
    ) {
        while !input.is_exhausted() {
            let start = input.position().byte_index();
            if let Ok(pseudo) = input.try_parse(target) {
                let matches = match pseudo {
                    Target::Selection => name.is_none(),
                    Target::Universal => name.is_some(),
                    Target::Named(n) => name == Some(n.as_str()),
                };
                edits.push((start, input.position().byte_index(), matches));
                continue;
            }
            if matches!(
                input.next_including_whitespace_and_comments(),
                Ok(Token::CurlyBracketBlock)
            ) && depth < 64
            {
                let _ = input.parse_nested_block::<_, _, ()>(|nested| {
                    visit(nested, name, edits, depth + 1);
                    Ok(())
                });
            }
        }
    }
    let mut edits = Vec::new();
    visit(&mut Parser::new(css), name, &mut edits, 0);
    let mut out = String::with_capacity(css.len());
    let mut cursor = 0;
    for (lo, hi, selected) in edits {
        out.push_str(&css[cursor..lo]);
        if !selected {
            out.push_str(":not(*)");
        }
        out.push_str("::selection");
        cursor = hi;
    }
    out.push_str(&css[cursor..]);
    out
}

fn cascade(page: &PageState, dom: &Dom, name: Option<&str>) -> StyleEngine {
    let mut styles = StyleEngine::new(&media::device(page));
    styles.set_quirks_mode(dom.quirks_mode());
    let mut owners = HashMap::new();
    let sheets = collect_sheets(page, dom, &mut owners)
        .into_iter()
        .map(|(k, v)| (k, rules(&v, name)))
        .collect::<Vec<_>>();
    let keyed = sheets
        .iter()
        .map(|(k, s)| (*k, s.as_str()))
        .collect::<Vec<_>>();
    styles.set_scoped_stylesheets(&keyed, &owners);
    if page.fonts.generation.get() != 0 {
        styles.set_fonts(&crate::fonts::collection(page), page.fonts.generation.get());
    }
    styles.restyle(dom);
    styles
}

pub(crate) fn computed(page: &PageState, node: NodeId, name: &str, property: &str) -> String {
    let dom = page.dom.borrow();
    let mut styles = cascade(page, &dom, Some(name));
    styles
        .computed_style(&dom, node, Some(Pseudo::Selection))
        .map(|s| s.get(property))
        .unwrap_or_default()
}

pub fn text_highlights(page: &PageState, tree: &LayoutTree, dom: &Dom) -> Vec<TextHighlight> {
    let mut output = Vec::new();
    let mut append = |name: Option<&str>, ids: &[catpaw_js::ObjectId]| {
        let mut parts = ids
            .iter()
            .flat_map(|id| crate::range::highlight_parts(page, *id))
            .collect::<Vec<_>>();
        // A single highlight is a union, including when the same range is
        // registered twice or disjoint DOM ranges touch a common glyph.
        parts.sort_unstable_by_key(|&(node, lo, hi)| (node, lo, hi));
        parts.dedup_by(|later, earlier| {
            if earlier.0 == later.0 && earlier.2 >= later.1 {
                earlier.2 = earlier.2.max(later.2);
                true
            } else {
                false
            }
        });
        if parts.is_empty() {
            return;
        }
        let styles = cascade(page, dom, name);
        for (node, lo, hi) in parts {
            let Some(element) = dom.parent_element(node) else {
                continue;
            };
            let style = std::iter::once(element)
                .chain(dom.ancestors(element))
                .find_map(|el| styles.pseudo_style(el, Pseudo::Selection));
            if style.is_none() && name.is_some() {
                continue;
            }
            for (owner, rect) in tree.text_range_ink(dom, node, lo, hi) {
                if rect.width > 0. && rect.height > 0. {
                    output.push(TextHighlight::new(owner, node, rect, style.clone()));
                }
            }
        }
    };
    for layer in page.highlights.borrow().iter() {
        append(Some(&layer.name), &layer.ranges);
    }
    if let Some(id) = page.singletons.borrow().selection
        && let Some(Some(range)) =
            page.try_with::<crate::selection::SelectionObject, _>(id, |s| s.range)
    {
        append(None, &[range]);
    }
    output
}
