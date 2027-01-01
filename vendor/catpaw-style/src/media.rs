//! Media queries outside stylesheets (`window.matchMedia`).

use std::borrow::Cow;

use cssparser::Parser;
use selectors::kleene_value::KleeneValue;
use selectors::matching::QuirksMode;
use style::custom_properties::AttrTaint;
use style::media_queries::MediaList;
use style::parser::ParserContext;
use style::queries::condition::{Operator, QueryCondition};
use style::servo_arc::Arc;
use style::stylesheets::{CssRuleType, CustomMediaEvaluator, Namespaces, Origin, UrlExtraData};
use style::values::computed::Context;
use style_traits::{ParsingMode, ToCss};
use url::Url;

use crate::engine::{StyleOptions, make_device, set_prefs};

/// Evaluate a sizes list against the same CSS viewport used for media
/// queries. Stylo parses the conditions, units, math and 100vw default.
pub fn image_source_size(text: &str, options: &StyleOptions) -> f32 {
    use style::values::specified::source_size_list::SourceSizeList;
    set_prefs();
    let data = UrlExtraData(Arc::new(options.base_url.clone()));
    let namespaces = Namespaces::default();
    let context = ParserContext::new(
        Origin::Author,
        &data,
        Some(CssRuleType::Media),
        ParsingMode::DEFAULT,
        QuirksMode::NoQuirks,
        Cow::Borrowed(&namespaces),
        None,
        None,
        AttrTaint::default(),
    );
    let mut parser = Parser::new(text);
    SourceSizeList::parse(&context, &mut parser)
        .evaluate(&make_device(options), QuirksMode::NoQuirks)
        .to_f32_px()
}

/// A parsed media query list.
pub struct MediaQueryList(MediaList);

impl MediaQueryList {
    /// Parses a media query list. Like CSS, this never fails: a query that
    /// is not understood is kept, and never matches.
    pub fn parse(text: &str) -> Self {
        let url_data = UrlExtraData(Arc::new(Url::parse("about:blank").expect("valid URL")));
        let namespaces = Namespaces::default();
        let mut context = ParserContext::new(
            Origin::Author,
            &url_data,
            Some(CssRuleType::Media),
            ParsingMode::DEFAULT,
            QuirksMode::NoQuirks,
            Cow::Borrowed(&namespaces),
            None,
            None,
            AttrTaint::default(),
        );
        let mut parser = Parser::new(text);
        Self(MediaList::parse(&mut context, &mut parser))
    }

    /// Individual serialized queries, including functions with nested commas.
    pub fn queries(&self) -> Vec<String> {
        self.0
            .media_queries
            .iter()
            .map(|q| q.to_css_string())
            .collect()
    }

    /// The list in its serialized form.
    pub fn text(&self) -> String {
        self.0.to_css_string()
    }

    /// Whether the list matches a device with the given characteristics.
    pub fn matches(&self, options: &StyleOptions) -> bool {
        self.matches_in_frame(options, options)
    }

    pub fn matches_in_frame(&self, options: &StyleOptions, screen: &StyleOptions) -> bool {
        set_prefs();
        let device = crate::engine::make_device_with_fonts(
            options,
            screen,
            crate::fonts::CatFontMetricsProvider::new(),
        );
        Context::for_media_query_evaluation(&device, QuirksMode::NoQuirks, |cx| {
            self.0.is_empty()
                || self.0.media_queries.iter().any(|q| {
                    let mut matched = if q.media_type.matches(device.media_type()) {
                        q.condition
                            .as_ref()
                            .map_or(KleeneValue::True, |c| evaluate(c, cx, screen))
                    } else {
                        KleeneValue::False
                    };
                    if matches!(q.qualifier, Some(style::media_queries::Qualifier::Not)) {
                        matched = !matched;
                    }
                    matched.to_bool(false)
                })
        })
    }
}

// The Servo feature table doesn't describe every output capability. Only
// recognize complete, valid feature expressions. Unknowns must survive
// negation and participate in the usual three-valued logic.
fn evaluate(c: &QueryCondition, cx: &Context, screen: &StyleOptions) -> KleeneValue {
    match c {
        QueryCondition::Not(inner) => !evaluate(inner, cx, screen),
        QueryCondition::InParens(inner) => evaluate(inner, cx, screen),
        QueryCondition::Operation(parts, Operator::And) => {
            KleeneValue::any_false(parts.iter(), |c| evaluate(c, cx, screen))
        }
        QueryCondition::Operation(parts, Operator::Or) => {
            KleeneValue::any(parts.iter(), |c| evaluate(c, cx, screen))
        }
        QueryCondition::GeneralEnclosed(raw, _)
            if let Some(value) = output_feature(raw, screen) =>
        {
            value
        }
        _ => c.matches(
            cx,
            &mut CustomMediaEvaluator::none(),
            &mut style::dom::AttributeTracker::new_dummy(),
        ),
    }
}

fn output_feature(raw: &str, screen: &StyleOptions) -> Option<KleeneValue> {
    let raw = raw.strip_prefix('(')?;
    let text = raw
        .strip_suffix(')')
        .unwrap_or(raw)
        .trim()
        .to_ascii_lowercase();
    let mut input = Parser::new(&text);
    let name = input.expect_ident_cloned().ok()?;
    let (prefix, feature) = if let Some(n) = name.strip_prefix("min-") {
        ("min", n)
    } else if let Some(n) = name.strip_prefix("max-") {
        ("max", n)
    } else {
        ("", &*name)
    };
    let boolean = input.is_exhausted();
    if boolean && !prefix.is_empty() {
        return None;
    }
    if !boolean {
        input.expect_colon().ok()?;
    }
    if feature == "device-aspect-ratio" {
        // Reuse Stylo's <ratio> grammar with the screen as reference.
        let ratio = format!(
            "({})",
            text.replacen("device-aspect-ratio", "aspect-ratio", 1)
        );
        let query = MediaQueryList::parse(&ratio);
        return Some(Context::for_media_query_evaluation(
            &make_device(screen),
            QuirksMode::NoQuirks,
            |cx| query.0.matches(cx, &mut CustomMediaEvaluator::none()),
        ));
    }
    let result = match feature {
        "color" | "color-index" | "monochrome" | "grid" => {
            let depth = if feature == "color" { 8 } else { 0 };
            if boolean {
                depth > 0
            } else {
                let n = input.expect_integer().ok()?;
                if feature == "grid" && (!prefix.is_empty() || !(0..=1).contains(&n)) {
                    return None;
                }
                match prefix {
                    "min" => depth >= n,
                    "max" => depth <= n,
                    _ => depth == n,
                }
            }
        }
        "overflow-inline" | "overflow-block" | "update" if prefix.is_empty() => {
            if boolean {
                true
            } else {
                let value = input.expect_ident().ok()?;
                match (feature, &**value) {
                    (_, "none") | ("overflow-block", "paged") | ("update", "slow") => false,
                    ("overflow-inline" | "overflow-block", "scroll") | ("update", "fast") => true,
                    _ => return None,
                }
            }
        }
        _ => return None,
    };
    input.is_exhausted().then_some(if result {
        KleeneValue::True
    } else {
        KleeneValue::False
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_against_the_viewport() {
        let options = StyleOptions::default(); // 1280x720, light
        let matches = |q: &str| MediaQueryList::parse(q).matches(&options);
        assert!(matches(""));
        assert!(matches("screen"));
        assert!(!matches("print"));
        assert!(matches("(min-width: 800px)"));
        assert!(!matches("(max-width: 800px)"));
        assert!(matches("(min-width: 800px) and (orientation: landscape)"));
        assert!(matches("print, (width >= 1000px)"));
        assert!(!matches("(prefers-color-scheme: dark)"));
        assert!(matches("(prefers-color-scheme: light)"));
        assert!(!matches("(this-is-not: a-feature)"));

        let dark = StyleOptions {
            dark_mode: true,
            ..StyleOptions::default()
        };
        assert!(MediaQueryList::parse("(prefers-color-scheme: dark)").matches(&dark));
    }

    #[test]
    fn frame_queries_distinguish_output_and_viewport() {
        let screen = StyleOptions::default();
        let frame = StyleOptions {
            viewport_width: 400.,
            viewport_height: 400.,
            ..screen.clone()
        };
        let matches = |q: &str| MediaQueryList::parse(q).matches_in_frame(&frame, &screen);
        assert!(matches(
            "(aspect-ratio: 1/1) and (device-aspect-ratio: 16/9)"
        ));
        assert!(matches("(color: 8) and (grid: 0) and (update: fast)"));
        assert!(!matches("not (grid: 2)"));
        assert!(!matches("not (unknown-output: 0)"));
        assert!(matches("(unknown-output: 0) or (min-color: 8)"));
    }

    #[test]
    fn serializes_the_parsed_list() {
        assert_eq!(
            MediaQueryList::parse("SCREEN  and (min-width:10px)").text(),
            "screen and (min-width: 10px)"
        );
        let unknown = MediaQueryList::parse("(nonsense");
        assert!(!unknown.matches(&StyleOptions::default()));
        assert!(!unknown.text().is_empty());
    }
}

/// Use the same syntax as the CSS property, ignoring invalid directives.
pub(crate) fn document_scheme(
    dom: &catpaw_dom::Dom,
    data: &UrlExtraData,
    prefer_dark: bool,
) -> Option<bool> {
    use style::parser::Parse;
    use style::values::specified::color::{ColorScheme, ColorSchemeFlags};
    let namespaces = Namespaces::default();
    let context = ParserContext::new(
        Origin::Author,
        data,
        None,
        ParsingMode::DEFAULT,
        QuirksMode::NoQuirks,
        Cow::Borrowed(&namespaces),
        None,
        None,
        AttrTaint::default(),
    );
    for id in dom.descendants(dom.document()) {
        if !dom.is_html_element(id, "meta")
            || !dom
                .attr(id, "name")
                .is_some_and(|v| v.eq_ignore_ascii_case("color-scheme"))
        {
            continue;
        }
        let Some(content) = dom.attr(id, "content") else {
            continue;
        };
        let mut input = Parser::new(content);
        let Ok(scheme) = input.parse_entirely(|p| ColorScheme::parse(&context, p)) else {
            continue;
        };
        let dark = scheme.bits.contains(ColorSchemeFlags::DARK);
        let light = scheme.bits.contains(ColorSchemeFlags::LIGHT);
        return Some(dark && (prefer_dark || !light));
    }
    None
}
