/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! CSS Values 5 inline conditionals. Preserve each arm's token boundaries
//! independently so substitution never evaluates an unused fallback.

use super::*;
use crate::context::QuirksMode;
use crate::parser::ParserContext;
use crate::queries::QueryStyleRange;
use crate::stylesheets::{CssRuleType, CustomMediaEvaluator, Origin};
use selectors::kleene_value::KleeneValue;
use style_traits::ParsingMode;

#[derive(Clone, Debug, MallocSizeOf, PartialEq, ToShmem)]
pub(crate) struct Branch {
    pub(crate) condition: VariableValue,
    pub(crate) value: VariableValue,
    pub(crate) names: Vec<Name>,
    property: Atom,
    occurrence: usize,
}

fn invalid() -> ParseError {
    ParseError::custom(StyleParseErrorKind::UnspecifiedError)
}

// In a style feature, bare dashed identifiers (unlike those on the
// right-hand side of a colon) are themselves custom property references.
fn operands(input: &mut Parser, style: bool, names: &mut Vec<Name>) -> Result<(), ParseError> {
    while let Ok(token) = input.next() {
        match token {
            Token::Ident(name) if style => {
                if let Ok(name) = parse_name(name) {
                    names.push(Atom::from(name));
                }
            }
            Token::Colon if style => break,
            Token::ParenthesisBlock => input.parse_nested_block(|p| operands(p, style, names))?,
            Token::Function(name) if name.eq_ignore_ascii_case("style") => {
                input.parse_nested_block(|p| operands(p, true, names))?;
            }
            _ => {}
        }
    }
    input.expect_no_error_token()?;
    Ok(())
}

pub(super) fn parse(
    p: &mut Parser,
    namespaces: Option<&FxHashMap<Prefix, Namespace>>,
    url: &UrlExtraData,
) -> Result<Box<[Branch]>, ParseError> {
    let mut branches = Vec::new();
    while !p.is_exhausted() {
        let start = p.position();
        let end = loop {
            let pos = p.position();
            match p.next_including_whitespace_and_comments()? {
                Token::Colon => break pos,
                Token::Function(_)
                | Token::ParenthesisBlock
                | Token::SquareBracketBlock
                | Token::CurlyBracketBlock => {
                    p.parse_nested_block(|p| p.expect_no_error_token().map_err(ParseError::from))?;
                }
                Token::Semicolon | Token::Delim('!') => return Err(invalid()),
                _ => {}
            }
        };
        let text = p.slice(start..end).trim_ascii();
        if text.is_empty() {
            return Err(invalid());
        }
        let mut names = Vec::new();
        operands(&mut Parser::new(text), false, &mut names)?;
        let condition =
            Parser::new(text).parse_entirely(|i| VariableValue::parse(i, namespaces, url))?;
        p.skip_whitespace();
        let start = p.position();
        let mut value = VariableValue::parse(p, namespaces, url)?;
        // A declaration value inside if() keeps its trailing whitespace.
        let raw = p.slice_from(start);
        value.css.push_str(&raw[raw.trim_ascii_end().len()..]);
        branches.push(Branch {
            condition,
            value,
            names,
            property: Atom::default(),
            occurrence: 0,
        });
        if !p.is_exhausted() {
            p.expect_semicolon()?;
        }
    }
    if branches.is_empty() {
        return Err(invalid());
    }
    Ok(branches.into_boxed_slice())
}

struct Evaluation<'a, 'b> {
    parser: ParserContext<'a>,
    ctx: &'a computed::Context<'b>,
    stylist: &'a Stylist,
    functions: &'a ComputedSubstitutionFunctions,
}

impl VariableValue {
    // Property-scoped samples need to distinguish declarations even when
    // their token streams are identical. Ordinary values require no extra atom.
    pub(crate) fn for_property(mut self, name: impl FnOnce() -> Atom) -> Self {
        if self.references.refs.iter().any(|r| r.branches.is_some()) {
            let mut index = 0;
            self.bind_conditions(&name(), &mut index);
        }
        self
    }

    fn bind_conditions(&mut self, name: &Atom, index: &mut usize) {
        for reference in &mut self.references.refs {
            if let Some(branches) = &mut reference.branches {
                for branch in branches.iter_mut() {
                    branch.property = name.clone();
                    branch.occurrence = *index;
                    *index += 1;
                    branch.condition.bind_conditions(name, index);
                    branch.value.bind_conditions(name, index);
                }
            }
        }
    }
}

impl Branch {
    pub(crate) fn matches<'a>(
        &'a self,
        functions: &'a ComputedSubstitutionFunctions,
        stylist: &Stylist,
        ctx: &computed::Context,
        tracker: &mut AttributeTracker,
        seen: &mut SmallVec<[&'a Name; 8]>,
        tainted: &mut bool,
    ) -> bool {
        let mut attr_taint = AttrTaint::default();
        let Ok(result) = substitute_internal(
            &self.condition,
            functions,
            stylist,
            ctx,
            tracker,
            seen,
            Some(&mut attr_taint),
        ) else {
            return false;
        };
        // A query of an attribute-derived custom property also controls
        // which branch can supply a URL, even without a literal attr() here.
        *tainted |= result.attr_tainted
            || self.names.iter().any(|name| {
                let registration = stylist.get_custom_property_registration(name);
                functions
                    .get_var(registration, name)
                    .is_some_and(|value| value.attr_tainted)
            });
        let text = result.css.trim_ascii();
        if text.eq_ignore_ascii_case("else") {
            return true;
        }
        let eval = Evaluation {
            parser: ParserContext::new(
                Origin::Author,
                &self.condition.url_data,
                Some(CssRuleType::Style),
                ParsingMode::DEFAULT,
                QuirksMode::NoQuirks,
                Default::default(),
                None,
                None,
                attr_taint,
            ),
            functions,
            ctx,
            stylist,
        };
        let mut expanded = String::new();
        let text = if text
            .as_bytes()
            .windows(7)
            .any(|w| w.eq_ignore_ascii_case(b"random("))
        {
            let mut samples = Samples {
                branch: self,
                evaluation: &eval,
                tracker,
                index: 0,
            };
            if samples
                .expand(&mut Parser::new(text), &mut expanded, false)
                .is_err()
            {
                return false;
            }
            &expanded
        } else {
            text
        };
        Parser::new(text)
            .parse_entirely(|p| eval.condition(p, false, tracker))
            .is_ok_and(|v| v.to_bool(false))
    }
}

impl Evaluation<'_, '_> {
    fn condition(
        &self,
        p: &mut Parser,
        style: bool,
        tracker: &mut AttributeTracker,
    ) -> Result<KleeneValue, ParseError> {
        if style {
            if let Ok(range) =
                p.try_parse(|p| p.parse_entirely(|p| QueryStyleRange::parse(&self.parser, p)))
            {
                return Ok(range.evaluate_inline(self.ctx, tracker, self.functions));
            }
            if let Ok(name) = p.try_parse(|p| {
                let ident = p.expect_ident()?;
                parse_name(ident).map(Atom::from).map_err(|_| invalid())
            }) {
                let registration = self.stylist.get_custom_property_registration(&name);
                let current = self.functions.get_var(registration, &name);
                if p.is_exhausted() {
                    let initial = registration
                        .initial_value
                        .as_ref()
                        .and_then(|v| compute_variable_value(v, registration, self.ctx));
                    return Ok((current.map(|v| &v.v) != initial.as_ref().map(|v| &v.v)).into());
                }
                p.expect_colon()?;
                let start = p.position();
                p.expect_no_error_token()?;
                let css = p.slice_from(start).trim_ascii();
                let inherited = || {
                    self.ctx
                        .builder
                        .inherited_style
                        .custom_properties()
                        .get(registration, &name)
                };
                let equal = match Parser::new(css)
                    .parse_entirely(|i| CSSWideKeyword::parse(i).map_err(|_| invalid()))
                {
                    Ok(CSSWideKeyword::Inherit) => current == inherited(),
                    Ok(CSSWideKeyword::Unset) if registration.inherits() => current == inherited(),
                    Ok(CSSWideKeyword::Initial | CSSWideKeyword::Unset) => {
                        let initial = registration
                            .initial_value
                            .as_ref()
                            .and_then(|v| compute_variable_value(v, registration, self.ctx));
                        current == initial.as_ref()
                    }
                    Ok(_) => false,
                    Err(_) if registration.is_universal() => current
                        .and_then(|v| v.as_universal())
                        .is_some_and(|v| v.css == css),
                    Err(_) => compute_value(
                        css,
                        self.parser.url_data,
                        registration,
                        self.ctx,
                        Default::default(),
                    )
                    .is_ok_and(|v| current.is_some_and(|actual| actual.v == v.v)),
                };
                return Ok(equal.into());
            }
        }
        let negated = p.try_parse(|p| p.expect_ident_matching("not")).is_ok();
        let mut result = self.term(p, style, tracker)?;
        if negated {
            return Ok(!result);
        }
        let mut operator = None;
        while !p.is_exhausted() {
            let ident = p.expect_ident()?;
            let and = ident.eq_ignore_ascii_case("and");
            if (!and && !ident.eq_ignore_ascii_case("or")) || operator.is_some_and(|v| v != and) {
                return Err(invalid());
            }
            operator = Some(and);
            let rhs = self.term(p, style, tracker)?;
            result = if and { result & rhs } else { result | rhs };
        }
        Ok(result)
    }

    fn term(
        &self,
        p: &mut Parser,
        style: bool,
        tracker: &mut AttributeTracker,
    ) -> Result<KleeneValue, ParseError> {
        match p.next()? {
            Token::ParenthesisBlock => p.parse_nested_block(|p| self.condition(p, style, tracker)),
            Token::Function(name) if !style && name.eq_ignore_ascii_case("style") => {
                p.parse_nested_block(|p| self.condition(p, true, tracker))
            }
            Token::Function(name) if !style && name.eq_ignore_ascii_case("supports") => p
                .parse_nested_block(|p| {
                    let cond =
                        crate::stylesheets::supports_rule::parse_condition_or_declaration(p)?;
                    Ok(cond.eval(&self.parser).into())
                }),
            Token::Function(name) if !style && name.eq_ignore_ascii_case("media") => p
                .parse_nested_block(|p| {
                    let start = p.position();
                    p.expect_no_error_token()?;
                    let css = format!("({})", p.slice_from(start));
                    let mut parser = ParserContext::new(
                        Origin::Author,
                        self.parser.url_data,
                        Some(CssRuleType::Media),
                        ParsingMode::DEFAULT,
                        QuirksMode::NoQuirks,
                        Default::default(),
                        None,
                        None,
                        Default::default(),
                    );
                    let list =
                        crate::media_queries::MediaList::parse(&mut parser, &mut Parser::new(&css));
                    Ok(list
                        .evaluate(
                            self.stylist.device(),
                            parser.quirks_mode,
                            &mut CustomMediaEvaluator::none(),
                        )
                        .into())
                }),
            Token::Function(_) => Ok(KleeneValue::Unknown),
            _ => Err(invalid()),
        }
    }
}

// Resolve number-valued random() operands in style ranges after var()
// substitution. Tokenization keeps strings and unrelated functions intact.
struct Samples<'a, 'b, 'c> {
    branch: &'a Branch,
    evaluation: &'a Evaluation<'a, 'b>,
    tracker: &'a AttributeTracker<'c>,
    index: usize,
}

impl Samples<'_, '_, '_> {
    fn expand(
        &mut self,
        p: &mut Parser,
        out: &mut String,
        in_style: bool,
    ) -> Result<(), ParseError> {
        let mut start = p.position();
        loop {
            let pos = p.position();
            let Ok(token) = p.next_including_whitespace_and_comments() else {
                break;
            };
            match token {
                Token::Function(n) if in_style && n.eq_ignore_ascii_case("random") => {
                    out.push_str(p.slice(start..pos));
                    let value = p.parse_nested_block(|p| self.number(p))?;
                    out.push_str(&format!("calc({value})"));
                    start = p.position();
                }
                Token::Function(n)
                    if n.eq_ignore_ascii_case("style")
                        || in_style && n.eq_ignore_ascii_case("calc") =>
                {
                    out.push_str(p.slice_from(start));
                    p.parse_nested_block(|p| self.expand(p, out, true))?;
                    out.push(')');
                    start = p.position();
                }
                Token::ParenthesisBlock => {
                    out.push_str(p.slice_from(start));
                    p.parse_nested_block(|p| self.expand(p, out, in_style))?;
                    out.push(')');
                    start = p.position();
                }
                _ => {}
            }
        }
        out.push_str(p.slice_from(start));
        Ok(())
    }

    fn number(&mut self, p: &mut Parser) -> Result<f32, ParseError> {
        use crate::parser::Parse;
        use crate::values::computed::ToComputedValue;
        use crate::values::specified::Number;
        use std::hash::{BuildHasher, RandomState};
        use std::sync::LazyLock;

        static SAMPLES: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        let eval = self.evaluation;
        let numeric = |p: &mut Parser| -> Result<f32, ParseError> {
            Ok(Number::parse(&eval.parser, p)?.to_computed_value(eval.ctx))
        };
        let index = self.index;
        self.index += 1;
        let base = if p.try_parse(|p| p.expect_ident_matching("fixed")).is_ok() {
            let fixed = numeric(p)?;
            p.expect_comma()?;
            fixed.clamp(0., 1.)
        } else {
            let mut element = false;
            let mut property = false;
            let mut indexed = false;
            let mut name = None;
            while let Ok(ident) = p.try_parse(|p| p.expect_ident_cloned()) {
                if !element && ident.eq_ignore_ascii_case("element-scoped") {
                    element = true;
                } else if !property && ident.eq_ignore_ascii_case("property-scoped") {
                    property = true;
                } else if !property && ident.eq_ignore_ascii_case("property-index-scoped") {
                    property = true;
                    indexed = true;
                } else if name.is_none() && parse_name(&ident).is_ok() {
                    name = Some(ident);
                } else {
                    return Err(invalid());
                }
            }
            if element || property || name.is_some() {
                p.expect_comma()?;
            } else {
                element = true;
                property = true;
                indexed = true;
            }
            let key = (
                std::ptr::from_ref(eval.stylist),
                name,
                element.then(|| self.tracker.context.opaque_element()),
                property.then_some(&self.branch.property),
                indexed.then_some((self.branch.occurrence, index)),
            );
            (SAMPLES.hash_one(key) >> 40) as f32 / 16_777_216.
        };
        let min = numeric(p)?;
        p.expect_comma()?;
        let max = numeric(p)?;
        let step = if p.try_parse(|p| p.expect_comma()).is_ok() {
            numeric(p)?
        } else {
            0.
        };
        if max <= min {
            return Ok(min);
        }
        let span = max - min;
        Ok(if step > 0. {
            let count = (span / step).floor();
            min + (base * (count + 1.)).floor().min(count) * step
        } else {
            min + span * base
        })
    }
}
