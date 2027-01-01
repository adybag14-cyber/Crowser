//! Selector queries for the DOM APIs: `querySelector(All)`, `matches`,
//! `closest`.
//!
//! These run Stylo's selector matching without any style data. Elements need
//! no style slot: pseudo-class state and ids are derived from the markup.

use catpaw_dom::{Dom, NodeId};
use selectors::SelectorList;
use style::dom::TDocument;
use style::dom_apis::{self, MayUseInvalidation, QueryAll, QueryFirst, QuerySelectorAllResult};
use style::selector_parser::{SelectorImpl, SelectorParser};
use style::servo_arc::Arc;
use style::shared_lock::SharedRwLock;
use style::stylesheets::UrlExtraData;
use url::Url;

use crate::node::{CatNode, with_style_context};
use crate::table::StyleTable;

thread_local! {
    /// An empty style table: queries never read style data.
    static QUERY_TABLE: StyleTable = StyleTable::new(SharedRwLock::new());
    static URL_DATA: UrlExtraData =
        UrlExtraData(Arc::new(Url::parse("about:blank").expect("valid URL")));
}

/// A parsed selector list.
pub struct Selectors(SelectorList<SelectorImpl>);

impl Selectors {
    /// Parses a selector list; `None` if it is not valid (callers throw a
    /// `SyntaxError`).
    pub fn parse(css: &str) -> Option<Self> {
        crate::engine::set_prefs();
        URL_DATA.with(|url_data| {
            SelectorParser::parse_author_origin_no_namespace(css, url_data)
                .ok()
                .map(Selectors)
        })
    }
}

fn with_query_context<R>(dom: &Dom, f: impl FnOnce() -> R) -> R {
    QUERY_TABLE.with(|table| with_style_context(dom, table, f))
}

/// Whether `element` matches any selector in the list.
pub fn matches(dom: &Dom, element: NodeId, selectors: &Selectors) -> bool {
    if !dom.is_element(element) {
        return false;
    }
    with_query_context(dom, || {
        let quirks = TDocument::quirks_mode(&CatNode::new(dom.owner_document(element)));
        dom_apis::element_matches(&CatNode::new(element), &selectors.0, quirks)
    })
}

/// The nearest inclusive ancestor of `element` that matches.
pub fn closest(dom: &Dom, element: NodeId, selectors: &Selectors) -> Option<NodeId> {
    if !dom.is_element(element) {
        return None;
    }
    with_query_context(dom, || {
        let quirks = TDocument::quirks_mode(&CatNode::new(dom.owner_document(element)));
        dom_apis::element_closest(CatNode::new(element), &selectors.0, quirks).map(|e| e.id)
    })
}

/// The first descendant of `root` (in tree order) that matches.
pub fn query_first(dom: &Dom, root: NodeId, selectors: &Selectors) -> Option<NodeId> {
    with_query_context(dom, || {
        let mut result: Option<CatNode> = None;
        dom_apis::query_selector::<CatNode, QueryFirst>(
            CatNode::new(root),
            &selectors.0,
            &mut result,
            MayUseInvalidation::No,
        );
        result.map(|e| e.id)
    })
}

/// A restricted grammar for a single compound selector in standards
/// mode. Lowercase type and attribute names work unchanged in foreign
/// content. Only the structural :last-child pseudo is recognized.
fn simple_matches<'a>(
    dom: &'a Dom,
    root: NodeId,
    css: &'a str,
) -> Option<impl Iterator<Item = NodeId> + 'a> {
    fn ident(s: &str) -> bool {
        s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    }
    let document = dom.document_data_of(dom.owner_document(root))?;
    if document.is_xml {
        return None;
    }
    let (css, last) = css
        .strip_suffix(":last-child")
        .map_or((css, false), |s| (s, true));
    let (head, attr) = match css.split_once('[') {
        Some((head, key)) => {
            let key = key.strip_suffix(']')?;
            let (key, value) = if let Some((name, raw)) = key.split_once('=') {
                // Restrict equality to case-sensitive data attributes and
                // literal values. Leave escapes and modifiers to Stylo.
                if !name.starts_with("data-") {
                    return None;
                }
                let value = if ident(raw) {
                    raw
                } else {
                    let quote = raw.chars().next()?;
                    if !matches!(quote, '\'' | '"') {
                        return None;
                    }
                    let v = raw.strip_prefix(quote)?.strip_suffix(quote)?;
                    if !v
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_ ".contains(&b))
                    {
                        return None;
                    }
                    v
                };
                (name, Some(value))
            } else {
                (key, None)
            };
            if !ident(key) {
                return None;
            }
            (head, Some((key, value)))
        }
        None => (css, None),
    };
    let mut parts = head.split('.');
    let tag = parts.next()?;
    let first = parts.next();
    let second = parts.next();
    // A DOMParser document can have a different quirks mode from
    // the active document. Let Stylo fold class names in quirks mode.
    if (first.is_some() && document.quirks_mode != catpaw_dom::QuirksMode::NoQuirks)
        || parts.next().is_some()
        || (!tag.is_empty() && !ident(tag))
        || (tag.is_empty() && first.is_none() && attr.is_none())
        || first.is_some_and(|s| !ident(s))
        || second.is_some_and(|s| !ident(s))
    {
        return None;
    }
    Some(dom.descendants(root).filter(move |&node| {
        let Some(el) = dom.element(node) else {
            return false;
        };
        if (!tag.is_empty() && &*el.name.local != tag)
            || attr.is_some_and(|(a, value)| {
                el.attr(a)
                    .is_none_or(|actual| value.is_some_and(|v| v != actual))
            })
        {
            return false;
        }
        if let Some(first) = first {
            let mut seen = false;
            let mut other = second.is_none();
            for token in el.classes() {
                seen |= token == first;
                other |= Some(token) == second;
                if seen && other {
                    break;
                }
            }
            if !seen || !other {
                return false;
            }
        }
        if last {
            let mut next = dom.next_sibling(node);
            while let Some(sibling) = next {
                if dom.is_element(sibling) {
                    return false;
                }
                next = dom.next_sibling(sibling);
            }
        }
        true
    }))
}

/// Short circuit at the first match, including in detached subtrees.
pub fn query_simple_first(dom: &Dom, root: NodeId, css: &str) -> Option<Option<NodeId>> {
    Some(simple_matches(dom, root, css)?.next())
}

pub fn query_simple(dom: &Dom, root: NodeId, css: &str) -> Option<Vec<NodeId>> {
    Some(simple_matches(dom, root, css)?.collect())
}

/// Every descendant of `root` that matches, in tree order.
pub fn query_all(dom: &Dom, root: NodeId, selectors: &Selectors) -> Vec<NodeId> {
    with_query_context(dom, || {
        let mut results = QuerySelectorAllResult::<CatNode>::new();
        dom_apis::query_selector::<CatNode, QueryAll>(
            CatNode::new(root),
            &selectors.0,
            &mut results,
            MayUseInvalidation::No,
        );
        results.into_iter().map(|e| e.id).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use catpaw_dom::{HtmlParseOptions, parse_html};

    fn doc(html: &str) -> Dom {
        parse_html(html, &HtmlParseOptions::default()).dom
    }

    fn find(dom: &Dom, local: &str) -> NodeId {
        dom.descendants(dom.document())
            .find(|&n| dom.is_html_element(n, local))
            .unwrap()
    }

    #[test]
    fn simple_queries_match_stylo_and_leave_other_syntax_to_the_parser() {
        let dom = doc(
            "<!doctype html><p class='row even' data-i></p><p class='ROW'></p><svg><g class='row even' data-i='3'/></svg>",
        );
        let root = dom.document();
        for css in [
            "p",
            "p.row",
            ".row.even[data-i]",
            "[data-i]",
            "g",
            ".row.row",
            "p:last-child",
            ".row.even:last-child",
            "g[data-i]:last-child",
            "g[data-i='3']",
            ".row[data-i=\"\"]",
            "[data-i=word]",
        ] {
            let parsed = Selectors::parse(css).unwrap();
            assert_eq!(
                query_simple_first(&dom, root, css).unwrap(),
                query_first(&dom, root, &parsed)
            );
            assert_eq!(
                query_simple(&dom, root, css).unwrap(),
                query_all(&dom, root, &parsed)
            );
        }
        for css in [
            "",
            ".",
            "p.",
            ".1",
            ".a..b",
            "p[id=x]",
            "p,div",
            "p:not(.a)",
            "p > b",
            "[x][y]",
            ".R",
        ] {
            assert!(query_simple(&dom, root, css).is_none());
        }
        let quirks = doc("<p class='ROW'>");
        assert!(query_simple(&quirks, quirks.document(), ".row").is_none());
    }

    #[test]
    fn queries_without_style_data() {
        let dom = doc(
            r#"<div id="a" class="x y"><p class="x">one</p><span><p id="deep">two</p></span></div>
               <input type="checkbox" checked><a href="/l">l</a><button disabled>b</button>"#,
        );
        let root = dom.document();
        let all = |css: &str| query_all(&dom, root, &Selectors::parse(css).unwrap()).len();
        assert_eq!(all("p"), 2);
        assert_eq!(all("div > p"), 1);
        assert_eq!(all("#deep"), 1);
        assert_eq!(all(".x"), 2);
        assert_eq!(all("div.x.y p"), 2);
        assert_eq!(all("input:checked"), 1);
        assert_eq!(all("a:link, button:disabled"), 2);
        assert_eq!(all("[class~=y]"), 1);
        assert_eq!(all("p:first-child"), 2);
        assert_eq!(all("p:nth-child(2)"), 0);
        assert!(Selectors::parse("p >").is_none());
        assert!(Selectors::parse("").is_none());

        let div = find(&dom, "div");
        let first = query_first(&dom, div, &Selectors::parse("p").unwrap()).unwrap();
        assert_eq!(dom.text_content(first), "one");
        // :scope refers to the query root.
        let scoped = query_all(&dom, div, &Selectors::parse(":scope > p").unwrap());
        assert_eq!(scoped.len(), 1);
        // The root itself is never part of the result.
        assert!(query_first(&dom, div, &Selectors::parse("div").unwrap()).is_none());
    }

    #[test]
    fn matches_and_closest() {
        let dom = doc(r#"<section class="s"><div><p id="p">x</p></div></section>"#);
        let p = find(&dom, "p");
        assert!(matches(&dom, p, &Selectors::parse("section p").unwrap()));
        assert!(!matches(&dom, p, &Selectors::parse("section > p").unwrap()));
        let section = closest(&dom, p, &Selectors::parse(".s").unwrap()).unwrap();
        assert!(dom.is_html_element(section, "section"));
        assert_eq!(closest(&dom, p, &Selectors::parse("p").unwrap()), Some(p));
        assert_eq!(
            closest(&dom, p, &Selectors::parse("article").unwrap()),
            None
        );
    }

    #[test]
    fn works_on_detached_subtrees() {
        let mut dom = doc("<p>attached</p>");
        let div = dom.create_html_element("div", Vec::new());
        let span = dom.create_html_element("span", vec![catpaw_dom::Attr::html("class", "k")]);
        dom.append_child(div, span);
        let found = query_all(&dom, div, &Selectors::parse("span.k").unwrap());
        assert_eq!(found, vec![span]);
        assert!(matches(&dom, span, &Selectors::parse("div > .k").unwrap()));
    }
}
