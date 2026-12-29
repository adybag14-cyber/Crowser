//! The CSSOM's view of a style sheet: its top-level rules, each parsed
//! and serialised back, which is what `cssRules[i].cssText` reports and
//! what the engine is given once script has edited a sheet.

use selectors::matching::QuirksMode;
use style::media_queries::MediaList;
use style::servo_arc::Arc;
use style::shared_lock::{Locked, SharedRwLock, ToCssWithGuard};
use style::stylesheets::{
    AllowImportRules, CssRule, CssRuleType, Origin, Stylesheet, UrlExtraData,
};
use style::stylesheets::{
    ImportRule, StylesheetLoader,
    import_rule::{ImportLayer, ImportSheet, ImportSupportsCondition},
};
use url::Url;

use crate::engine::set_prefs;

/// A detached copy of the parsed rule. Script edits stay in this sheet's
/// CSSOM entry until the next style update reparses the changed sheet.
#[derive(Clone, Debug)]
struct CounterRule(style::counter_style::CounterStyleRule);

impl PartialEq for CounterRule {
    fn eq(&self, other: &Self) -> bool {
        self.0.name() == other.0.name() && self.0.descriptors() == other.0.descriptors()
    }
}
impl Eq for CounterRule {}

/// CSSPropertyRule descriptors, separate from declaration blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyDescriptors {
    pub name: String,
    pub syntax: String,
    pub inherits: bool,
    pub initial_value: Option<String>,
}

/// CSSOM metadata for a parsed import. The page's resource loader owns
/// actual requests and permissions separately from this synchronous parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportInfo {
    pub href: String,
    pub layer: Option<String>,
    pub supports: Option<String>,
    pub enabled: bool,
    pub media: String,
}

struct RuleParser;
impl StylesheetLoader for RuleParser {
    fn request_stylesheet(
        &self,
        url: style::values::CssUrl,
        source_location: cssparser::SourceLocation,
        lock: &SharedRwLock,
        media: Arc<Locked<MediaList>>,
        supports: Option<ImportSupportsCondition>,
        layer: ImportLayer,
    ) -> Arc<Locked<ImportRule>> {
        // Stylo obtains the media list from the child sheet during
        // serialization. This sheet represents the parsed prelude only.
        let base = url
            .url()
            .cloned()
            .unwrap_or_else(|| Arc::new(Url::parse("about:blank").unwrap()));
        let sheet = Stylesheet::from_str(
            "",
            UrlExtraData(base),
            Origin::Author,
            media,
            lock.clone(),
            None,
            None,
            QuirksMode::NoQuirks,
            AllowImportRules::No,
        );
        Arc::new(lock.wrap(ImportRule {
            url,
            stylesheet: ImportSheet::new(Arc::new(sheet)),
            layer,
            supports,
            source_location,
        }))
    }
}

/// A top-level rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// `CSSRule.type`: the historical constants, 0 for newer kinds of rule.
    pub kind: u16,
    pub import: Option<Box<ImportInfo>>,
    pub css_text: String,
    /// The selector list of a style rule.
    pub selector_text: Option<String>,
    /// The top-level prelude of an editable grouping rule.
    pub header: Option<String>,
    /// Parsed start and end selectors of a CSSScopeRule.
    pub scope: Option<Box<(Option<String>, Option<String>)>>,
    pub declarations: Option<String>,
    pub children: Vec<Rule>,
    counter: Option<Box<CounterRule>>,
    pub property: Option<Box<PropertyDescriptors>>,
    pub view_transition: Option<Box<(String, Vec<String>)>>,
}

/// `CSSRule.STYLE_RULE`.
pub const STYLE_RULE: u16 = 1;
/// `CSSRule.IMPORT_RULE`.
pub const IMPORT_RULE: u16 = 3;

fn rule_type(rule: &CssRule) -> u16 {
    match rule.rule_type() {
        CssRuleType::Style => 1,
        CssRuleType::Import => 3,
        CssRuleType::Media => 4,
        CssRuleType::FontFace => 5,
        CssRuleType::Page => 6,
        CssRuleType::Keyframes => 7,
        CssRuleType::Keyframe => 8,
        CssRuleType::Margin => 9,
        CssRuleType::Namespace => 10,
        CssRuleType::CounterStyle => 11,
        CssRuleType::Supports => 12,
        CssRuleType::Document => 13,
        CssRuleType::FontFeatureValues => 14,
        _ => 0,
    }
}

fn parse(css: &str, base: Option<&Url>, allow_imports: AllowImportRules) -> Vec<Rule> {
    set_prefs();
    let url = base
        .cloned()
        .unwrap_or_else(|| Url::parse("about:blank").expect("valid URL"));
    let lock = SharedRwLock::new();
    let sheet = Stylesheet::from_str(
        css,
        UrlExtraData(Arc::new(url)),
        Origin::Author,
        Arc::new(lock.wrap(MediaList::empty())),
        lock.clone(),
        Some(&RuleParser),
        None,
        QuirksMode::NoQuirks,
        allow_imports,
    );
    let guard = lock.read();
    sheet
        .contents
        .read_with(&guard)
        .rules
        .read_with(&guard)
        .0
        .iter()
        .map(|rule| rule_view(rule, &guard))
        .collect()
}

fn rule_view(rule: &CssRule, guard: &style::shared_lock::SharedRwLockReadGuard) -> Rule {
    let css_text = rule.to_css_string(guard);
    let mut selector_text = None;
    let mut declarations = None;
    let header = match rule {
        CssRule::Style(style) => {
            let style = style.read_with(guard);
            let mut out = style_traits::CssStringWriter::new();
            let _ = style.block.read_with(guard).to_css(&mut out);
            declarations = Some(out.to_string());
            let selector = cssparser::ToCss::to_css_string(&style.selectors);
            selector_text = Some(selector.clone());
            Some(selector)
        }
        CssRule::Page(rule) => {
            let page = rule.read_with(guard);
            let mut out = style_traits::CssStringWriter::new();
            let _ = page.block.read_with(guard).to_css(&mut out);
            declarations = Some(out.to_string());
            let selector = style_traits::ToCss::to_css_string(&page.selectors);
            let title = format!("@page {selector}");
            selector_text = Some(selector);
            Some(title.trim_end().to_string())
        }
        CssRule::PositionTry(rule) => {
            let rule = rule.read_with(guard);
            let mut out = style_traits::CssStringWriter::new();
            let _ = rule.block.read_with(guard).to_css(&mut out);
            declarations = Some(out.to_string());
            let name = style_traits::ToCss::to_css_string(&rule.name);
            Some(format!("@position-try {name}"))
        }
        CssRule::Media(_)
        | CssRule::Supports(_)
        | CssRule::Container(_)
        | CssRule::Scope(_)
        | CssRule::LayerBlock(_)
        | CssRule::StartingStyle(_) => {
            // A quoted string or function may itself contain a brace.
            // Walk CSS components and only accept the outer rule block.
            let mut input = cssparser::Parser::new(&css_text);
            let mut header = None;
            loop {
                let start = input.position();
                match input.next_including_whitespace() {
                    Ok(cssparser::Token::CurlyBracketBlock) => {
                        header = Some(css_text[..start.byte_index()].trim_end().to_owned());
                        break;
                    }
                    Ok(_) => (),
                    Err(_) => break,
                }
            }
            header
        }
        _ => None,
    };
    // Stylo stores animation keyframes outside the generic child-rule
    // list. Preserve each parsed selector and declaration block separately.
    let (header, children) = if let CssRule::Keyframes(rule) = rule {
        let animation = rule.read_with(guard);
        let mut name = style_traits::CssStringWriter::new();
        let _ = style_traits::ToCss::to_css(
            &animation.name,
            &mut style_traits::CssWriter::new(&mut name),
        );
        let children = animation
            .keyframes
            .iter()
            .map(|frame| {
                let frame = frame.read_with(guard);
                let mut declarations = style_traits::CssStringWriter::new();
                let _ = frame.block.read_with(guard).to_css(&mut declarations);
                let mut key = style_traits::CssStringWriter::new();
                let _ = style_traits::ToCss::to_css(
                    &frame.selector,
                    &mut style_traits::CssWriter::new(&mut key),
                );
                let key = key.to_string();
                Rule {
                    kind: 8,
                    import: None,
                    css_text: frame.to_css_string(guard),
                    selector_text: Some(key.clone()),
                    header: Some(key),
                    scope: None,
                    declarations: Some(declarations.to_string()),
                    children: Vec::new(),
                    counter: None,
                    property: None,
                    view_transition: None,
                }
            })
            .collect();
        (Some(format!("@keyframes {name}")), children)
    } else {
        (
            header.clone(),
            if header.is_some() {
                rule.children(guard)
                    .iter()
                    .map(|r| rule_view(r, guard))
                    .collect()
            } else {
                Vec::new()
            },
        )
    };
    Rule {
        kind: rule_type(rule),
        import: match rule {
            CssRule::Import(rule) => {
                use style_traits::ToCss;
                let r = rule.read_with(guard);
                Some(Box::new(ImportInfo {
                    href: r.url.as_str().to_owned(),
                    layer: match &r.layer {
                        ImportLayer::None => None,
                        ImportLayer::Anonymous => Some(String::new()),
                        ImportLayer::Named(name) => Some(name.to_css_string()),
                    },
                    supports: r.supports.as_ref().map(|s| s.condition.to_css_string()),
                    enabled: r.supports.as_ref().is_none_or(|s| s.enabled),
                    media: r
                        .stylesheet
                        .media(guard)
                        .map(ToCss::to_css_string)
                        .unwrap_or_default(),
                }))
            }
            _ => None,
        },
        view_transition: match rule {
            CssRule::ViewTransition(r) => {
                let navigation = r
                    .descriptors
                    .navigation
                    .map(|n| style_traits::ToCss::to_css_string(&n))
                    .unwrap_or_default();
                let types = r
                    .descriptors
                    .types
                    .as_ref()
                    .map(|t| t.value.iter().map(|name| name.0.to_string()).collect())
                    .unwrap_or_default();
                Some(Box::new((navigation, types)))
            }
            _ => None,
        },
        scope: match rule {
            CssRule::Scope(r) => Some(Box::new((
                r.bounds.start.as_ref().map(cssparser::ToCss::to_css_string),
                r.bounds.end.as_ref().map(cssparser::ToCss::to_css_string),
            ))),
            _ => None,
        },
        property: match rule {
            CssRule::Property(prop) => {
                let syntax = prop
                    .descriptors
                    .syntax
                    .as_ref()
                    .and_then(|s| s.specified_string())
                    .unwrap_or("*")
                    .to_string();
                let name = style_traits::ToCss::to_css_string(&prop.name);
                Some(Box::new(PropertyDescriptors {
                    name,
                    syntax,
                    inherits: matches!(
                        prop.descriptors.inherits,
                        Some(style::properties_and_values::rule::Inherits::True)
                    ),
                    initial_value: prop
                        .descriptors
                        .initial_value
                        .as_ref()
                        .map(|v| v.css_text().to_owned()),
                }))
            }
            _ => None,
        },
        counter: match rule {
            CssRule::CounterStyle(r) => Some(Box::new(CounterRule(r.read_with(guard).clone()))),
            _ => None,
        },
        css_text,
        selector_text,
        header,
        declarations,
        children,
    }
}

/// Consume one keyframe selector list and exactly one declaration block.
pub fn single_keyframe(text: &str) -> bool {
    let mut parser = cssparser::Parser::new(text);
    loop {
        let before = parser.position().byte_index();
        match parser.next() {
            Ok(cssparser::Token::CurlyBracketBlock) => {
                return key_text(&text[..before]).is_some() && parser.is_exhausted();
            }
            Ok(_) => continue,
            Err(_) => return false,
        }
    }
}

pub fn serialize_animation_name(name: &str) -> String {
    if name.is_empty() {
        return "\"\"".to_string();
    }
    style_traits::ToCss::to_css_string(&style::values::KeyframesName::from_ident(name))
}

pub fn parse_animation_name(input: &str) -> Option<String> {
    let mut parser = cssparser::Parser::new(input);
    parser
        .expect_ident_or_string()
        .ok()
        .map(|name| name.to_string())
}

/// Parse the entire keyframe selector list and serialize percentages.
pub fn key_text(text: &str) -> Option<String> {
    use style::stylesheets::keyframes_rule::KeyframeSelectors;
    let mut input = cssparser::Parser::new(text);
    let keys = input.parse_entirely(KeyframeSelectors::parse).ok()?;
    let mut value = style_traits::CssStringWriter::new();
    style_traits::ToCss::to_css(&keys, &mut style_traits::CssWriter::new(&mut value)).ok()?;
    Some(value.to_string())
}

/// The top-level rules of a sheet, in order. `allow_imports` is false for
/// constructed sheets, whose `@import` rules are dropped.
pub fn parse_rules(css: &str, base: Option<&Url>, allow_imports: bool) -> Vec<Rule> {
    let allow = if allow_imports {
        AllowImportRules::Yes
    } else {
        AllowImportRules::No
    };
    parse(css, base, allow)
}

/// Exactly one rule, as `insertRule()` requires.
pub fn parse_rule(css: &str, base: Option<&Url>) -> Result<Rule, String> {
    let mut rules = parse(css, base, AllowImportRules::Yes);
    match rules.len() {
        1 => Ok(rules.remove(0)),
        0 => Err("the rule could not be parsed".to_string()),
        _ => Err("more than one rule was given".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_top_level_rules() {
        let rules = parse_rules(
            "@import url(x.css); p, div > a { color: red; margin: 0 } @media (min-width: 1px) { b { x: 1; display: block } } @font-face { font-family: F; src: url(f.woff) } nonsense {",
            None,
            true,
        );
        // Import metadata survives the CSSOM parse. Constructed sheets
        // still drop imports, and an unclosed final block is a normal rule.
        let kinds: Vec<u16> = rules.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [3, 1, 4, 5, 1]);
        assert!(rules[0].import.is_some());
        assert_eq!(rules[1].css_text, "p, div > a { color: red; margin: 0px; }");
        assert_eq!(rules[1].selector_text.as_deref(), Some("p, div > a"));
        assert_eq!(
            rules[2].css_text,
            "@media (min-width: 1px) {\n  b { display: block; }\n}"
        );
        assert_eq!(rules[4].css_text, "nonsense { }");
        assert_eq!(
            parse_rules("@import url(x.css); a { b: c }", None, false).len(),
            1
        );
    }

    #[test]
    fn one_rule_at_a_time() {
        assert_eq!(
            parse_rule("a { color: blue }", None).unwrap().kind,
            STYLE_RULE
        );
        assert!(parse_rule("a { color: blue } b { }", None).is_err());
        assert!(parse_rule("", None).is_err());
        assert!(
            parse_rule("a {", None).is_ok(),
            "an unclosed block still parses"
        );
        assert!(parse_rule("@nonsense x;", None).is_err());
    }
}

impl Rule {
    /// Access one CSSCounterStyleRule attribute. Stylo's typed setter
    /// rejects invalid syntax and changes of algorithm without mutation.
    pub fn counter_descriptor(&mut self, key: &str, value: Option<&str>) -> Option<(String, bool)> {
        use std::borrow::Cow;
        use style::counter_style::{DescriptorId, parse_counter_style_name_definition};
        use style::custom_properties::AttrTaint;
        use style::parser::ParserContext;
        use style::stylesheets::Namespaces;
        use style_traits::{CssStringWriter, ParsingMode};
        let rule = &mut self.counter.as_mut()?.0;
        let id = match key {
            "name" => None,
            "system" => Some(DescriptorId::System),
            "symbols" => Some(DescriptorId::Symbols),
            "additiveSymbols" => Some(DescriptorId::AdditiveSymbols),
            "negative" => Some(DescriptorId::Negative),
            "prefix" => Some(DescriptorId::Prefix),
            "suffix" => Some(DescriptorId::Suffix),
            "range" => Some(DescriptorId::Range),
            "pad" => Some(DescriptorId::Pad),
            "fallback" => Some(DescriptorId::Fallback),
            "speakAs" => Some(DescriptorId::SpeakAs),
            _ => return None,
        };
        let mut changed = false;
        if let Some(value) = value {
            let mut input = cssparser::Parser::new(value);
            if let Some(id) = id {
                let base = UrlExtraData(Arc::new(Url::parse("about:blank").unwrap()));
                let namespaces = Namespaces::default();
                let context = ParserContext::new(
                    Origin::Author,
                    &base,
                    Some(CssRuleType::CounterStyle),
                    ParsingMode::DEFAULT,
                    QuirksMode::NoQuirks,
                    Cow::Borrowed(&namespaces),
                    None,
                    None,
                    AttrTaint::default(),
                );
                // A setter can fail after consuming a prefix. Publish only
                // when the entire descriptor and all system checks succeed.
                let mut candidate = rule.clone();
                if matches!(
                    input.parse_entirely(|p| candidate.set_descriptor(id, &context, p)),
                    Ok(true)
                ) {
                    *rule = candidate;
                    changed = true;
                }
            } else if let Ok(name) = input.parse_entirely(parse_counter_style_name_definition)
                && name != *rule.name()
            {
                rule.set_name(name);
                changed = true;
            }
            if changed {
                let lock = SharedRwLock::new();
                self.css_text = rule.to_css_string(&lock.read());
            }
        }
        let result = if let Some(id) = id {
            let mut out = CssStringWriter::new();
            rule.descriptors().get(id, &mut out).ok()?;
            out.to_string()
        } else {
            rule.name().0.to_string()
        };
        Some((result, changed))
    }
}
