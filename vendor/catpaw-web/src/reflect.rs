//! Reflection of content attributes as IDL attributes
//! (<https://html.spec.whatwg.org/multipage/#reflect>). The generated glue
//! calls these for every attribute the HTML IDL marks `[Reflect*]`.

use catpaw_dom::NodeId;
use catpaw_js::{Exception, Fallible, ObjectId};

use crate::element::{self, TokenListObject};
use crate::page::Cx;

/// The largest value an `unsigned long` reflecting attribute may hold.
const MAX_REFLECTED: u32 = 2_147_483_647;

fn is_html_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0C' | '\r')
}

pub use crate::dnd::is_draggable;
pub(crate) use catpaw_dom::parse_integer;

/// Return a live NodeList that tracks label association and tree order.
pub fn labels(cx: &Cx<'_>, element: NodeId) -> ObjectId {
    use crate::collections::{ListSource, node_list};
    node_list(cx.page, ListSource::Labels(element))
}

/// Descendants of the requested HTML type in tree order, live across
/// insertions, moves, and removals (map.areas and datalist.options).
pub fn descendants(cx: &Cx<'_>, root: NodeId, local: &str) -> ObjectId {
    use crate::collections::{ListSource, html_collection};
    html_collection(
        cx.page,
        ListSource::TagNameNS {
            root,
            namespace: catpaw_dom::ns!(html).to_string(),
            local: local.to_owned(),
        },
    )
}

fn progress(dom: &catpaw_dom::Dom, node: NodeId) -> (Option<f64>, f64) {
    let max = dom
        .attr(node, "max")
        .and_then(parse_float)
        .filter(|n| *n > 0.)
        .unwrap_or(1.);
    let value = dom
        .attr(node, "value")
        .map(|s| parse_float(s).unwrap_or(0.).clamp(0., max));
    (value, max)
}

pub fn progress_position(cx: &Cx<'_>, node: NodeId) -> f64 {
    let (value, max) = progress(&cx.dom(), node);
    value.map_or(-1., |v| v / max)
}

/// The obsolete color properties on Document forward only to a body,
/// never to a frameset or to a detached body from an earlier document.
pub fn color_body(cx: &Cx<'_>, document: NodeId) -> Option<NodeId> {
    let dom = cx.dom();
    crate::document::body(&dom, document).filter(|&n| dom.is_html_element(n, "body"))
}

/// Enumerated attributes limited to known values. Setters preserve the
/// supplied DOMString including its case and any unrecognized keywords.
pub fn limited_string(cx: &Cx<'_>, element: NodeId, attr: &str) -> String {
    let dom = cx.dom();
    let value = dom
        .attr(element, attr)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let known = match attr {
        "inputmode" => matches!(
            value.as_str(),
            "none" | "text" | "tel" | "url" | "email" | "numeric" | "decimal" | "search"
        ),
        "enterkeyhint" => matches!(
            value.as_str(),
            "enter" | "done" | "go" | "next" | "previous" | "search" | "send"
        ),
        "referrerpolicy" => crate::referrer::from_token(&value).is_some(),
        "scope" => matches!(value.as_str(), "row" | "col" | "rowgroup" | "colgroup"),
        "as" => value == "fetch" || crate::generated::RequestDestination::parse(&value).is_some(),
        "content" if value != "drawable" => return "fallback".to_owned(),
        "content" => true,
        _ => false,
    };
    if known { value } else { String::new() }
}

/// <https://html.spec.whatwg.org/multipage/#rules-for-parsing-floating-point-number-values>
pub(crate) fn parse_float(input: &str) -> Option<f64> {
    let s = input.trim_start_matches(is_html_whitespace);
    let bytes = s.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'-' | b'+')) {
        i += 1;
    }
    let int_start = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let mut seen_digit = i > int_start;
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        seen_digit = true;
    }
    if !seen_digit {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'-' | b'+')) {
            j += 1;
        }
        if bytes.get(j).is_some_and(u8::is_ascii_digit) {
            while bytes.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            i = j;
        }
    }
    s[..i]
        .trim_start_matches('+')
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

pub fn get_string(cx: &mut Cx<'_>, this: NodeId, attr: &str) -> Fallible<String> {
    if attr == "writingsuggestions" {
        let dom = cx.dom();
        let mut current = Some(this);
        while let Some(el) = current {
            if let Some(value) = dom.attr(el, attr) {
                return Ok((!value.eq_ignore_ascii_case("false")).to_string());
            }
            current = dom
                .parent_element(el)
                .filter(|&id| dom.element(id).is_some_and(|e| e.is_html()));
        }
        return Ok("true".into());
    }
    if attr == "closedby" && cx.dom().is_html_element(this, "dialog") {
        return Ok(crate::overlays::closed_by(&cx.dom(), this).to_owned());
    }
    if attr == "command" && cx.dom().is_html_element(this, "button") {
        return Ok(crate::overlays::command(&cx.dom(), this));
    }
    let value = element::get_attr(cx, this, attr);
    if attr == "autocomplete" {
        let dom = cx.dom();
        let hidden = dom.is_html_element(this, "input")
            && dom
                .attr(this, "type")
                .is_some_and(|t| t.eq_ignore_ascii_case("hidden"));
        return Ok(crate::forms::autocomplete(
            value.as_deref().unwrap_or_default(),
            hidden,
        ));
    }
    if attr == "label" && value.is_none() && cx.dom().is_html_element(this, "option") {
        return Ok(crate::forms::option_text(&cx.dom(), this));
    }
    Ok(value.unwrap_or_default())
}

pub fn get_form_autocomplete(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
    Ok(match element::get_attr(cx, this, "autocomplete") {
        Some(v) if v.eq_ignore_ascii_case("off") => "off",
        _ => "on",
    }
    .to_string())
}

pub fn get_form_method(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
    let Some(v) = element::get_attr(cx, this, "formmethod") else {
        return Ok(String::new());
    };
    Ok(if v.eq_ignore_ascii_case("post") {
        "post"
    } else if v.eq_ignore_ascii_case("dialog") {
        "dialog"
    } else {
        "get"
    }
    .to_string())
}

pub fn get_form_enctype(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
    let Some(v) = element::get_attr(cx, this, "formenctype") else {
        return Ok(String::new());
    };
    Ok(if v.eq_ignore_ascii_case("multipart/form-data") {
        "multipart/form-data"
    } else if v.eq_ignore_ascii_case("text/plain") {
        "text/plain"
    } else {
        "application/x-www-form-urlencoded"
    }
    .to_string())
}

pub fn set_string(cx: &mut Cx<'_>, this: NodeId, attr: &str, value: String) -> Fallible<()> {
    // Setting a source via the IDL is a relevant mutation even when
    // the resolved URL and density are unchanged.
    if matches!(attr, "src" | "srcset" | "sizes") && cx.dom().is_html_element(this, "img") {
        crate::canvas::discard_image(cx.page, this);
    }
    element::set_attr(cx, this, attr, value)?;
    if attr == "src" && cx.dom().is_html_element(this, "input") {
        crate::canvas::queue_source_update(cx.page, this, attr);
    }
    Ok(())
}

pub fn get_nullable_string(cx: &mut Cx<'_>, this: NodeId, attr: &str) -> Fallible<Option<String>> {
    Ok(element::get_attr(cx, this, attr))
}

pub fn set_nullable_string(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    value: Option<String>,
) -> Fallible<()> {
    match value {
        Some(value) => element::set_attr(cx, this, attr, value),
        None => {
            element::remove_attr(cx, this, attr);
            Ok(())
        }
    }
}

pub fn get_bool(cx: &mut Cx<'_>, this: NodeId, attr: &str) -> Fallible<bool> {
    Ok(element::get_attr(cx, this, attr).is_some())
}

pub fn set_bool(cx: &mut Cx<'_>, this: NodeId, attr: &str, value: bool) -> Fallible<()> {
    if value {
        element::set_attr(cx, this, attr, String::new())
    } else {
        element::remove_attr(cx, this, attr);
        Ok(())
    }
}

pub fn get_long(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    default: i32,
    limit: &str,
) -> Fallible<i32> {
    let non_negative = limit == "non_negative";
    // A non-negative attribute without an explicit default reads as -1.
    let default = if non_negative && default == 0 {
        -1
    } else {
        default
    };
    let parsed = element::get_attr(cx, this, attr)
        .and_then(|v| parse_integer(&v))
        .and_then(|v| i32::try_from(v).ok())
        .filter(|v| !non_negative || *v >= 0);
    Ok(parsed.unwrap_or(default))
}

pub fn set_long(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    value: i32,
    limit: &str,
) -> Fallible<()> {
    if limit == "non_negative" && value < 0 {
        return Err(Exception::index_size(format!(
            "The value {value} is negative"
        )));
    }
    element::set_attr(cx, this, attr, value.to_string())
}

pub fn get_unsigned_long(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    default: u32,
    limit: &str,
) -> Fallible<u32> {
    if matches!(attr, "width" | "height") && cx.dom().is_html_element(this, "input") {
        if !crate::canvas::image_button(&cx.dom(), this) {
            return Ok(0);
        }
        let (width, height) = crate::canvas::image_dimensions(cx.page, this);
        return Ok(if attr == "width" { width } else { height });
    }
    let positive = limit != "none";
    let default = if positive && default == 0 { 1 } else { default };
    let minimum = if positive { 1 } else { 0 };
    let parsed = element::get_attr(cx, this, attr).and_then(|v| parse_integer(&v));
    // Table spans have their own clamped range. Only rowspan allows
    // zero, meaning all remaining rows in the group.
    if matches!(attr, "span" | "colspan" | "rowspan") {
        let (min, max) = if attr == "rowspan" {
            (0, 65534)
        } else {
            (1, 1000)
        };
        return Ok(parsed.filter(|v| *v >= 0).unwrap_or(1).clamp(min, max) as u32);
    }
    let parsed = parsed
        .filter(|v| (minimum..=i64::from(MAX_REFLECTED)).contains(v))
        .map(|v| v as u32);
    Ok(parsed.unwrap_or(default))
}

pub fn set_unsigned_long(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    value: u32,
    default: u32,
    limit: &str,
) -> Fallible<()> {
    let positive = limit != "none";
    let default = if positive && default == 0 { 1 } else { default };
    if limit == "positive" && value == 0 {
        return Err(Exception::index_size("The value must be greater than zero"));
    }
    let out_of_range = value > MAX_REFLECTED || (positive && value == 0);
    let value = if out_of_range { default } else { value };
    element::set_attr(cx, this, attr, value.to_string())
}

pub fn get_double(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    default: f64,
    limit: &str,
) -> Fallible<f64> {
    if cx.dom().is_html_element(this, "progress") {
        let (value, max) = progress(&cx.dom(), this);
        return Ok(if attr == "max" {
            max
        } else {
            value.unwrap_or(0.)
        });
    }
    if cx.dom().is_html_element(this, "meter") {
        // Each fallback or bound uses the already normalized endpoints.
        let dom = cx.dom();
        let number = |name| dom.attr(this, name).and_then(parse_float);
        let min = number("min").unwrap_or(0.);
        let max = number("max").unwrap_or(1.).max(min);
        let low = || number("low").unwrap_or(min).clamp(min, max);
        return Ok(match attr {
            "min" => min,
            "max" => max,
            "low" => low(),
            "high" => number("high").unwrap_or(max).clamp(low(), max),
            "optimum" => number("optimum")
                .unwrap_or_else(|| min.midpoint(max))
                .clamp(min, max),
            _ => number("value").unwrap_or(0.).clamp(min, max),
        });
    }
    let positive = limit != "none";
    let parsed = element::get_attr(cx, this, attr)
        .and_then(|v| parse_float(&v))
        .filter(|v| !positive || *v > 0.0);
    Ok(parsed.unwrap_or(default))
}

pub fn set_double(
    cx: &mut Cx<'_>,
    this: NodeId,
    attr: &str,
    value: f64,
    limit: &str,
) -> Fallible<()> {
    if limit != "none" && value <= 0.0 {
        return Ok(());
    }
    // Use the same shortest decimal and exponent thresholds as Web IDL.
    let serialized = cx.script.to_dom_string(&catpaw_js::Value::Number(value))?;
    element::set_attr(cx, this, attr, serialized)
}

/// A URL attribute: the value resolved against the document base URL, or the
/// raw value when it does not parse.
pub fn get_url(cx: &mut Cx<'_>, this: NodeId, attr: &str) -> Fallible<String> {
    if attr == "formaction" && element::get_attr(cx, this, attr).is_none_or(|v| v.is_empty()) {
        let dom = cx.dom();
        return Ok(dom
            .document_data_of(dom.owner_document(this))
            .and_then(|d| d.url.as_ref())
            .map(ToString::to_string)
            .unwrap_or_else(|| cx.page.url.borrow().to_string()));
    }
    let Some(value) = element::get_attr(cx, this, attr) else {
        return Ok(String::new());
    };
    let base = if attr == "href" && cx.dom().is_html_element(this, "base") {
        let dom = cx.dom();
        let doc = dom.owner_document(this);
        let data = dom.document_data_of(doc);
        data.and_then(|d| d.about_base.clone().or_else(|| d.url.clone()))
            .or_else(|| url::Url::parse("about:blank").ok())
    } else {
        crate::node::base_url(cx, this)
    };
    let url = base.and_then(|base| {
        crate::hyperlink::resolve(&base, &value, crate::hyperlink::document_encoding(cx))
    });
    Ok(match url {
        Some(url) => url.to_string(),
        None => value,
    })
}

pub fn get_token_list(cx: &mut Cx<'_>, this: NodeId, attr: &str) -> Fallible<ObjectId> {
    Ok(cx.page.alloc(TokenListObject {
        element: this,
        attr: attr.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_integers_like_html() {
        assert_eq!(parse_integer("42"), Some(42));
        assert_eq!(parse_integer("  -7px"), Some(-7));
        assert_eq!(parse_integer("+3"), Some(3));
        assert_eq!(parse_integer("x1"), None);
        assert_eq!(parse_integer(""), None);
        assert_eq!(parse_integer("99999999999999999999"), Some(i64::MAX));
    }

    #[test]
    fn parses_floats_like_html() {
        assert_eq!(parse_float("1.5"), Some(1.5));
        assert_eq!(parse_float(" -2e3x"), Some(-2000.0));
        assert_eq!(parse_float(".5"), Some(0.5));
        assert_eq!(parse_float("5."), Some(5.0));
        assert_eq!(parse_float("1.e2tail"), Some(100.0));
        assert_eq!(parse_float(".e2"), None);
        assert_eq!(parse_float("1e"), Some(1.0));
        assert_eq!(parse_float("abc"), None);
    }
}
