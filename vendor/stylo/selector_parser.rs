/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The pseudo-classes and pseudo-elements supported by the style system.

#![deny(missing_docs)]

use crate::derives::*;
use crate::stylesheets::{Namespaces, Origin, UrlExtraData};
use crate::values::serialize_atom_identifier;
use crate::Atom;
use cssparser::{match_ignore_ascii_case, Parser as CssParser};
use dom::ElementState;
use selectors::parser::{ParseRelative, SelectorList};
use std::fmt::{self, Debug, Write};
use style_traits::{CssWriter, ParseError, ToCss};

/// A convenient alias for the type that represents an attribute value used for
/// selector parser implementation.
pub type AttrValue = <SelectorImpl as ::selectors::SelectorImpl>::AttrValue;

#[cfg(feature = "servo")]
pub use crate::servo::selector_parser::*;

#[cfg(feature = "gecko")]
pub use crate::gecko::selector_parser::*;

#[cfg(feature = "servo")]
pub use crate::servo::selector_parser::ServoElementSnapshot as Snapshot;

#[cfg(feature = "gecko")]
pub use crate::gecko::snapshot::GeckoElementSnapshot as Snapshot;

#[cfg(feature = "servo")]
pub use crate::servo::restyle_damage::ServoRestyleDamage as RestyleDamage;

#[cfg(feature = "gecko")]
pub use crate::gecko::restyle_damage::GeckoRestyleDamage as RestyleDamage;

/// A view-transition selector suffix. A literal '*' token and an escaped
/// identifier spelling '*' have different matching and specificity.
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
#[allow(missing_docs)]
pub enum TransitionKind {
    Root,
    Group,
    Children,
    Pair,
    Old,
    New,
}

impl TransitionKind {
    fn css(self) -> &'static str {
        match self {
            Self::Root => "view-transition",
            Self::Group => "view-transition-group",
            Self::Children => "view-transition-group-children",
            Self::Pair => "view-transition-image-pair",
            Self::Old => "view-transition-old",
            Self::New => "view-transition-new",
        }
    }
}

/// Parsed name, class list and optional structural pseudo-class.
#[derive(Clone, Debug)]
#[allow(missing_docs)]
pub struct TransitionSelector {
    pub kind: TransitionKind,
    pub name: Option<String>,
    pub classes: Vec<String>,
    pub only: bool,
    implicit: bool,
}

impl TransitionSelector {
    /// Consume precisely the pseudo-element and its optional :only-child.
    /// Keep whitespace tokens between the name, periods and class names.
    pub fn parse(p: &mut cssparser::Parser<'_>) -> Option<Self> {
        use crate::values::CustomIdent;
        use TransitionKind::*;
        use cssparser::Token;
        for _ in 0..2 {
            if !matches!(p.next_including_whitespace(), Ok(Token::Colon)) {
                return None;
            }
        }
        let kind = match p.next_including_whitespace().ok()? {
            Token::Ident(v) if v.eq_ignore_ascii_case(Root.css()) => Root,
            Token::Function(v) => [Group, Children, Pair, Old, New]
                .into_iter()
                .find(|k| v.eq_ignore_ascii_case(k.css()))?,
            _ => return None,
        };
        let mut result = Self {
            kind,
            name: None,
            classes: Vec::new(),
            only: false,
            implicit: false,
        };
        if kind == Root {
            return Some(result);
        }
        p.parse_nested_block::<_, _, ()>(|args| {
            args.skip_whitespace();
            if args.try_parse(|a| a.expect_delim('*')).is_err() {
                if let Ok(id) = args.try_parse(|a| CustomIdent::parse(a, &[])) {
                    result.name = Some(id.0.to_string());
                } else {
                    result.implicit = true;
                }
            }
            while !args.is_exhausted() {
                if !matches!(args.next_including_whitespace()?, Token::Delim('.')) {
                    return Err(cssparser::ParseError::custom(()));
                }
                let Token::Ident(class) = args.next_including_whitespace()? else {
                    return Err(cssparser::ParseError::custom(()));
                };
                CustomIdent::from_ident(class, &[])
                    .map_err(|_| cssparser::ParseError::custom(()))?;
                result.classes.push(class.to_string());
            }
            if result.implicit && result.classes.is_empty() {
                return Err(cssparser::ParseError::custom(()));
            }
            Ok(())
        })
        .ok()?;
        result.only = p.try_parse(|p| {
            if matches!(p.next_including_whitespace(), Ok(Token::Colon))
                && matches!(p.next_including_whitespace(), Ok(Token::Ident(v)) if v.eq_ignore_ascii_case("only-child")) {
                Ok(())
            } else {
                Err(())
            }
        }).is_ok();
        Some(result)
    }

    /// Serialize the suffix with escaped identifiers.
    pub fn serialize(&self) -> String {
        let mut text = format!("::{}", self.kind.css());
        if self.kind != TransitionKind::Root {
            text.push('(');
            if let Some(name) = &self.name {
                let _ = cssparser::serialize_identifier(name, &mut text);
            } else if !self.implicit {
                text.push('*');
            }
            for class in &self.classes {
                text.push('.');
                let _ = cssparser::serialize_identifier(class, &mut text);
            }
            text.push(')');
            if self.only {
                text.push_str(":only-child");
            }
        }
        text
    }
}

/// DOM queries never match pseudo-elements. Validate each transition
/// suffix with the CSSOM grammar, then keep only the pseudo tree root in
/// the query matcher. The CSSOM retains the name, classes and specificity
/// for the separate transition tree. Do not descend into functions (e.g.
/// :not()), or accept anything except a comma or end after the suffix.
#[cfg(feature = "servo")]
fn dom_transition_selectors(input: &str) -> Option<String> {
    let mut tokens = CssParser::new(input);
    let mut result = String::new();
    let mut offset = 0;
    while !tokens.is_exhausted() {
        let start = tokens.position().byte_index();
        if let Ok(pseudo) = tokens.try_parse(|p| TransitionSelector::parse(p).ok_or(())) {
            if pseudo.kind != TransitionKind::Root {
                let end = tokens.position().byte_index();
                if !tokens.is_exhausted() && tokens.try_parse(|p| p.expect_comma()).is_err() {
                    return None;
                }
                result.push_str(&input[offset..start]);
                result.push_str("::view-transition");
                offset = end;
            }
        } else {
            tokens.next_including_whitespace().ok()?;
        }
    }
    if offset == 0 {
        return None;
    }
    result.push_str(&input[offset..]);
    Some(result)
}

/// Servo's selector parser.
#[derive(MallocSizeOf)]
pub struct SelectorParser<'a> {
    /// The origin of the stylesheet we're parsing.
    pub stylesheet_origin: Origin,
    /// The namespace set of the stylesheet.
    pub namespaces: &'a Namespaces,
    /// The extra URL data of the stylesheet, which is used to look up
    /// whether we are parsing a chrome:// URL style sheet.
    pub url_data: &'a UrlExtraData,
    /// Whether we're parsing selectors for `@supports`
    pub for_supports_rule: bool,
}

impl<'a> SelectorParser<'a> {
    /// Parse a selector list with an author origin and without taking into
    /// account namespaces.
    ///
    /// This is used for some DOM APIs like `querySelector`.
    pub fn parse_author_origin_no_namespace(
        input: &str,
        url_data: &UrlExtraData,
    ) -> Result<SelectorList<SelectorImpl>, ParseError> {
        let namespaces = Namespaces::default();
        let parser = SelectorParser {
            stylesheet_origin: Origin::Author,
            namespaces: &namespaces,
            url_data,
            for_supports_rule: false,
        };
        #[cfg(feature = "servo")]
        if input.contains("::") && input.contains('(') {
            if let Some(query) = dom_transition_selectors(input) {
                return SelectorList::parse(
                    &parser,
                    &mut CssParser::new(&query),
                    ParseRelative::No,
                );
            }
        }
        SelectorList::parse(&parser, &mut CssParser::new(input), ParseRelative::No)
    }

    /// Whether we're parsing selectors in a user-agent stylesheet.
    pub fn in_user_agent_stylesheet(&self) -> bool {
        matches!(self.stylesheet_origin, Origin::UserAgent)
    }

    /// Whether we're parsing selectors in a stylesheet that has chrome
    /// privilege.
    pub fn chrome_rules_enabled(&self) -> bool {
        self.url_data.chrome_rules_enabled() || self.stylesheet_origin == Origin::User
    }
}

/// This enumeration determines how a pseudo-element cascades.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PseudoElementCascadeType {
    /// Eagerly cascaded pseudo-elements are "normal" pseudo-elements (i.e.
    /// `::before` and `::after`). They inherit styles normally as another
    /// selector would do, and they're computed as part of the cascade.
    ///
    /// These kind of pseudo-elements require more up-front computation and
    /// storage and thus should used for public pseudo-elements that can be used
    /// on many element types (such as `::before` and `::after`).
    Eager,
    /// Lazy pseudo-elements are affected by selector matching, but they're only
    /// computed when needed, and not before. They're useful for general
    /// pseudo-elements that are not very common or that do not apply to many
    /// elements. For instance in Servo this is used for `::backdrop` and
    /// `::marker`.
    Lazy,
    /// Precomputed pseudo-elements skip the cascade process entirely, mostly as
    /// an optimisation since they are private pseudo-elements (like
    /// `::-servo-details-content`).
    ///
    /// This pseudo-elements are resolved on the fly using *only* global rules
    /// (rules of the form `*|*`), and applying them to the parent style so are
    /// mainly useful for user-agent stylesheets.
    Precomputed,
}

/// A per-pseudo map, from a given pseudo to a `T`.
#[derive(Clone, MallocSizeOf)]
pub struct PerPseudoElementMap<T> {
    sparse: [i8; PSEUDO_COUNT],
    dense: Vec<T>,
}

impl<T> Default for PerPseudoElementMap<T> {
    fn default() -> Self {
        Self {
            dense: Vec::new(),
            sparse: [const { -1 }; PSEUDO_COUNT],
        }
    }
}

impl<T> Debug for PerPseudoElementMap<T>
where
    T: Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_char('[')?;
        for idx in 0..=PSEUDO_COUNT {
            if idx > 0 {
                f.write_str(", ")?;
            }
            debug_assert!(self.sparse.get(idx).is_some());
            let i = self.sparse[idx];
            if i < 0 {
                None::<T>.fmt(f)?;
            } else {
                Some(&self.dense[i as usize]).fmt(f)?;
            }
        }
        f.write_char(']')
    }
}

impl<T> PerPseudoElementMap<T> {
    /// Get an entry in the map.
    pub fn get(&self, pseudo: &PseudoElement) -> Option<&T> {
        let idx = pseudo.index();
        debug_assert!(self.sparse.get(idx).is_some());
        let i = self.sparse[idx];
        if i < 0 {
            None
        } else {
            Some(&self.dense[i as usize])
        }
    }

    /// Clear this enumerated array.
    pub fn clear(&mut self) {
        self.dense.clear();
        self.sparse.fill(-1);
    }

    /// Set an entry value.
    ///
    /// Returns an error if the element is not a simple pseudo.
    pub fn set(&mut self, pseudo: &PseudoElement, value: T) {
        let idx = pseudo.index();
        let i = self.sparse[idx];
        if i < 0 {
            let i = self.dense.len() as i8;
            self.dense.push(value);
            self.sparse[idx] = i
        } else {
            self.dense[i as usize] = value
        }
    }

    /// Get an entry for `pseudo`, or create it with calling `f`.
    pub fn get_or_insert_with<F>(&mut self, pseudo: &PseudoElement, f: F) -> &mut T
    where
        F: FnOnce() -> T,
    {
        let idx = pseudo.index();
        let mut i = self.sparse[idx];
        if i < 0 {
            i = self.dense.len() as i8;
            debug_assert!(self.dense.len() < PSEUDO_COUNT);
            self.dense.push(f());
            self.sparse[idx] = i;
        }
        debug_assert!(self.dense.get(i as usize).is_some());
        &mut self.dense[i as usize]
    }

    /// Get an iterator for the entries.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.dense.iter()
    }

    /// Get a mutable iterator for the entries.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.dense.iter_mut()
    }
}

/// Values for the :dir() pseudo class
///
/// "ltr" and "rtl" values are normalized to lowercase.
#[derive(Clone, Debug, Eq, MallocSizeOf, PartialEq, ToShmem)]
pub struct Direction(pub Atom);

/// Horizontal values for the :dir() pseudo class
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HorizontalDirection {
    /// :dir(ltr)
    Ltr,
    /// :dir(rtl)
    Rtl,
}

impl Direction {
    /// Parse a direction value.
    pub fn parse(parser: &mut CssParser) -> Result<Self, ParseError> {
        let ident = parser.expect_ident()?;
        Ok(Direction(match_ignore_ascii_case! { &ident,
            "rtl" => atom!("rtl"),
            "ltr" => atom!("ltr"),
            _ => Atom::from(ident.as_ref()),
        }))
    }

    /// Convert this Direction into a HorizontalDirection, if applicable
    pub fn as_horizontal_direction(&self) -> Option<HorizontalDirection> {
        if self.0 == atom!("ltr") {
            Some(HorizontalDirection::Ltr)
        } else if self.0 == atom!("rtl") {
            Some(HorizontalDirection::Rtl)
        } else {
            None
        }
    }

    /// Gets the element state relevant to this :dir() selector.
    pub fn element_state(&self) -> ElementState {
        match self.as_horizontal_direction() {
            Some(HorizontalDirection::Ltr) => ElementState::LTR,
            Some(HorizontalDirection::Rtl) => ElementState::RTL,
            None => ElementState::empty(),
        }
    }
}

impl ToCss for Direction {
    fn to_css<W>(&self, dest: &mut CssWriter<W>) -> fmt::Result
    where
        W: Write,
    {
        serialize_atom_identifier(&self.0, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_build_and_set_arbitrary_index() {
        let mut map = <PerPseudoElementMap<i32>>::default();
        assert_eq!(map.get(&PseudoElement::After), None);
        map.set(&PseudoElement::After, 3);
        assert_eq!(map.get(&PseudoElement::After), Some(3).as_ref());

        assert_eq!(map.get(&PseudoElement::Marker), None);
        map.set(&PseudoElement::Marker, 8);
        assert_eq!(map.get(&PseudoElement::Marker), Some(8).as_ref());

        assert_eq!(
            map.get_or_insert_with(&PseudoElement::Marker, || { 10 }),
            &8
        );
        map.set(&PseudoElement::Marker, 9);
        assert_eq!(map.get(&PseudoElement::Marker), Some(9).as_ref());

        assert_eq!(
            map.get_or_insert_with(&PseudoElement::FirstLetter, || { 10 }),
            &10
        );
        assert_eq!(map.get(&PseudoElement::FirstLetter), Some(10).as_ref());
    }

    #[test]
    fn can_iter() {
        let mut map = <PerPseudoElementMap<i32>>::default();
        map.set(&PseudoElement::After, 3);
        map.set(&PseudoElement::Marker, 8);
        assert_eq!(map.iter().cloned().collect::<Vec<_>>(), vec![3, 8]);
    }
}
