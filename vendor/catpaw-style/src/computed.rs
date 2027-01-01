//! Computed styles as script sees them: `getComputedStyle()`.

use std::sync::OnceLock;

use style::properties::{
    ComputedValues, Importance, NonCustomPropertyId, PropertyDeclarationBlock,
    PropertyDeclarationId, PropertyId,
};
use style::servo_arc::Arc;
use style::values::resolved;

/// A pseudo-element whose style can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pseudo {
    Selection,
    Before,
    After,
    FirstLetter,
    Backdrop,
    Marker,
    Placeholder,
    FileSelectorButton,
    DetailsContent,
}

impl Pseudo {
    /// Parses the second argument of `getComputedStyle()`: `::before` and
    /// `::after`, also in their one-colon spelling.
    pub fn parse(text: &str) -> Option<Self> {
        let name = text.strip_prefix("::").or_else(|| text.strip_prefix(':'))?;
        if name.eq_ignore_ascii_case("before") {
            Some(Pseudo::Before)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("selection") {
            Some(Pseudo::Selection)
        } else if name.eq_ignore_ascii_case("after") {
            Some(Pseudo::After)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("backdrop") {
            Some(Pseudo::Backdrop)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("marker") {
            Some(Pseudo::Marker)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("placeholder") {
            Some(Pseudo::Placeholder)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("file-selector-button") {
            Some(Pseudo::FileSelectorButton)
        } else if text.starts_with("::") && name.eq_ignore_ascii_case("details-content") {
            Some(Pseudo::DetailsContent)
        } else if name.eq_ignore_ascii_case("first-letter") {
            Some(Pseudo::FirstLetter)
        } else {
            None
        }
    }
}

/// The computed style of an element or pseudo-element.
#[derive(Clone)]
pub struct ComputedStyle(pub(crate) Arc<ComputedValues>);

impl ComputedStyle {
    /// Access the cascade result for geometric resolution by the layout engine.
    pub fn values(&self) -> &ComputedValues {
        &self.0
    }
    /// The serialized value of `property`: a longhand, a shorthand or a
    /// custom property. Empty when there is no such property, or when a
    /// shorthand cannot stand for the values of its longhands.
    ///
    /// Without layout these are computed values throughout: lengths that
    /// depend on a box (`width: auto`, percentages) are not resolved.
    pub fn get(&self, property: &str) -> String {
        let Ok(id) = PropertyId::parse_enabled_for_all_content(property) else {
            return String::new();
        };
        let values = &*self.0;
        let id = match id {
            PropertyId::Custom(name) => {
                return values.computed_value_to_string(PropertyDeclarationId::Custom(&name));
            }
            PropertyId::NonCustom(id) => id,
        };
        match id.longhand_or_shorthand() {
            Ok(longhand) => {
                values.computed_value_to_string(PropertyDeclarationId::Longhand(longhand))
            }
            Err(shorthand) => {
                let mut block = PropertyDeclarationBlock::new();
                for longhand in shorthand.longhands() {
                    let mut context = resolved::Context {
                        style: values,
                        for_property: PropertyId::NonCustom(longhand.into()),
                        current_longhand: Some(longhand),
                    };
                    let declaration =
                        values.computed_or_resolved_declaration(longhand, Some(&mut context));
                    block.push(declaration, Importance::Normal);
                }
                let mut css = String::new();
                match block.shorthand_to_css(shorthand, &mut css) {
                    Ok(()) => css,
                    Err(_) => String::new(),
                }
            }
        }
    }

    /// The names of the custom properties that have a value, with their
    /// leading dashes.
    pub fn custom_properties(&self) -> Vec<String> {
        let properties = self.0.custom_properties();
        let mut names: Vec<String> = properties
            .inherited
            .iter()
            .chain(properties.non_inherited.iter())
            .map(|(name, _)| format!("--{name}"))
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }
}

/// The longhand properties a computed style lists, in alphabetical order.
pub fn longhand_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        crate::engine::set_prefs();
        let mut names: Vec<&'static str> = NonCustomPropertyId::iter()
            .filter(|id| PropertyId::NonCustom(*id).enabled_for_all_content())
            .filter_map(|id| id.as_longhand())
            .map(|id| id.name())
            // A computed declaration must expose a named getter for each
            // enumerated property. Stylo also has engine-only longhands.
            .filter(|name| crate::inline::idl_to_css_property(name).is_some())
            .collect();
        names.sort_unstable();
        names
    })
}

#[cfg(test)]
mod tests {
    use crate::{InlineStyle, Selectors, StyleEngine, StyleOptions, supports};
    use catpaw_dom::parse_html;
    use style::values::computed::Length;

    fn computed(css: &str) -> super::ComputedStyle {
        let dom = parse_html(
            &format!(r#"<!doctype html><div style="{css}"></div>"#),
            &Default::default(),
        )
        .dom;
        let target = dom
            .descendants(dom.document())
            .find(|&node| dom.is_html_element(node, "div"))
            .unwrap();
        let mut engine = StyleEngine::new(&StyleOptions::default());
        engine.set_quirks_mode(dom.quirks_mode());
        engine.computed_style(&dom, target, None).unwrap()
    }

    #[test]
    fn inline_conditions_visit_only_the_selected_arm() {
        let style = computed(
            "--size: 2em; --branch: if(style(--size > 1em): 9px; else: var(--branch)); \
             margin-left: var(--branch); padding-top: if(style(--missing): 1px; \
             media(min-color: 1) and supports(display: grid): 5px; else: 2px)",
        );
        assert_eq!(style.get("margin-left"), "9px");
        assert_eq!(style.get("padding-top"), "5px");
        let cycle = computed("--a: if(else: var(--a)); width: var(--a, 3px)");
        assert_eq!(cycle.get("width"), "3px");
    }

    #[test]
    fn trigger_defaults_and_parallel_lists() {
        let mut block = InlineStyle::parse("");
        let value = "--a view() contain 20% / cover, --b scroll()";
        assert!(supports::supports_declaration("timeline-trigger", value));
        assert!(block.set("timeline-trigger", value, false));
        assert_eq!(
            block.get("timeline-trigger-activation-range-end"),
            "contain, normal"
        );
        assert_eq!(
            block.get("timeline-trigger-active-range-start"),
            "cover, auto"
        );
        assert_eq!(block.get("timeline-trigger"), value);
        assert_eq!(computed(&block.css_text()).get("timeline-trigger"), value);
        assert!(block.set("timeline-trigger-name", "--a", false));
        assert_eq!(block.get("timeline-trigger"), "");
        assert!(!supports::supports_declaration("timeline-trigger", "--a /"));
    }

    #[test]
    fn preserve_color_operands_and_resolve_math_at_computed_time() {
        let style = InlineStyle::parse("color: hsl(from hsl(180 0% 50%) h s l)");
        assert_eq!(
            computed(&style.css_text()).get("color"),
            "color(srgb 0.5 0.5 0.5)"
        );
        let style = InlineStyle::parse("color: lab(50 calc(40% + 10%) none)");
        assert_eq!(style.get("color"), "lab(50 calc(50%) none)");
        assert_eq!(
            computed(&style.css_text()).get("color"),
            "lab(50 62.5 none)"
        );
        assert_eq!(
            computed("color: color-mix(in srgb, red 0%, blue 0%)").get("color"),
            "color(srgb 0.5 0 0.5 / 0)"
        );
    }

    #[test]
    fn stretch_constraints_use_the_margin_box() {
        let style =
            computed("min-inline-size: stretch; margin: auto 3px; padding: 2px; border: 1px solid");
        assert_eq!(style.get("min-width"), "stretch");
        let bound = style.values().stretch_constraint(true).unwrap();
        assert_eq!(bound.resolve(Length::new(80.0)).px(), 68.0);
        assert_eq!(bound.resolve(Length::new(9.0)).px(), 0.0);
        let extreme = computed("min-width: stretch; padding-left: 1e10px");
        assert!(extreme.values().stretch_constraint(true).is_none());
    }

    #[test]
    fn flow_aliases_and_transition_class_selectors() {
        let style = InlineStyle::parse("place-items: flex-start flex-end");
        assert_eq!(style.get("place-items"), "flex-start flex-end");
        assert_eq!(
            computed(&style.css_text()).get("place-items"),
            "flow-start flow-end"
        );
        assert!(Selectors::parse("main::view-transition-group(*.header.active)").is_some());
        assert!(Selectors::parse("::view-transition-old(*.)").is_none());
        assert!(Selectors::parse("::view-transition-image-pair(a b)").is_none());
    }

    #[test]
    fn interpolate_finite_and_automatic_gap_repeaters() {
        use style::values::animated::{Animate, Procedure};
        use style::values::generics::column::{RuleList, RulePart};

        let from = RuleList(vec![RulePart::Repeat(Some(2), vec![1.0f32, 3.0])]);
        let to = RuleList::one(5.0f32);
        let half = Procedure::Interpolate { progress: 0.5 };
        let result = from.animate(&to, half).unwrap();
        assert_eq!(result.0.len(), 4);
        assert_eq!(*result.at(3, 4), 4.0);
        let auto = RuleList(vec![RulePart::Repeat(None, vec![2.0f32])]);
        assert!(from.animate(&auto, half).is_err());
        let huge = RuleList(vec![RulePart::Repeat(Some(i32::MAX), vec![1.0f32])]);
        assert!(huge.animate(&to, half).is_err());
    }
}
