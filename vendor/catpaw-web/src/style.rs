//! `CSSStyleDeclaration` objects: `element.style` and the result of
//! `getComputedStyle()`.
//!
//! For inline styles the `style` content attribute is the single source of
//! truth. A parsed block can be reused only while the live attribute
//! exactly matches its recorded source. Mutations still go through the
//! normal attribute notifications, including reentrant custom elements.
//!
//! A computed style is a live, read-only view: every read asks the style
//! engine, which resolves the element's style again if the document has
//! changed since.

use catpaw_dom::NodeId;
use catpaw_js::{Exception, Fallible, ObjectId};
use catpaw_style::computed::longhand_names;
use catpaw_style::inline::{idl_to_css_property, is_supported_property};
use catpaw_style::{InlineStyle, Pseudo};

use crate::generated as web;
use crate::page::Cx;
use crate::{Web, element, platform_object, stylesheets};

/// The inline style of an element.
pub struct InlineStyleObject {
    element: NodeId,
}
platform_object!(InlineStyleObject, CSSStyleProperties);

/// Whose computed style a declaration shows.
#[derive(Clone)]
enum Subject {
    Highlight(String),
    Element,
    Pseudo(Pseudo),
    ViewTransition(stylesheets::view_styles::Target),
    /// A pseudo-element there are no styles for: nothing has a value.
    Nothing,
}

/// The computed style of an element or pseudo-element.
pub struct ComputedStyleObject {
    element: NodeId,
    subject: Subject,
}
platform_object!(ComputedStyleObject, CSSStyleProperties);

/// `getComputedStyle(element, pseudo)`.
pub(crate) fn computed_style(cx: &Cx<'_>, element: NodeId, pseudo: Option<&str>) -> ObjectId {
    // Only an argument that starts with a colon names a pseudo-element.
    let subject = match pseudo.filter(|p| p.starts_with(':')) {
        None => Subject::Element,
        Some(selector)
            if selector
                .get(..17)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("::view-transition")) =>
        {
            stylesheets::view_styles::parse(selector)
                .map_or(Subject::Nothing, Subject::ViewTransition)
        }
        Some(selector)
            if selector
                .get(..12)
                .is_some_and(|p| p.eq_ignore_ascii_case("::highlight(")) =>
        {
            stylesheets::highlights::name(selector).map_or(Subject::Nothing, Subject::Highlight)
        }
        Some(selector) => Pseudo::parse(selector).map_or(Subject::Nothing, Subject::Pseudo),
    };
    cx.page.alloc(ComputedStyleObject { element, subject })
}

/// What a declaration object is a view of.
pub struct RuleStyle {
    rule: ObjectId,
    descriptors: bool,
}
platform_object!(
    RuleStyle,
    |s| if s.descriptors {
        web::InterfaceId::CSSStyleDeclaration
    } else {
        web::InterfaceId::CSSStyleProperties
    },
    pinned = |s| vec![s.rule]
);

pub fn rule_style(cx: &mut Cx<'_>, rule: ObjectId) -> ObjectId {
    cx.pin(rule);
    let descriptors = crate::cssom::rule_name(cx.page, rule) == Some("CSSPositionTryRule");
    cx.page.alloc(RuleStyle { rule, descriptors })
}

pub fn declaration_parent(cx: &Cx<'_>, this: ObjectId) -> Option<ObjectId> {
    cx.page.try_with::<RuleStyle, _>(this, |s| s.rule)
}

enum Declaration {
    Rule(ObjectId),
    Inline(NodeId),
    Computed(NodeId, Subject),
}

fn declaration(cx: &Cx<'_>, this: ObjectId) -> Fallible<Declaration> {
    let inline = cx
        .page
        .try_with::<InlineStyleObject, _>(this, |style| style.element);
    if let Some(element) = inline {
        return Ok(Declaration::Inline(element));
    }
    if let Some(rule) = declaration_parent(cx, this) {
        return Ok(Declaration::Rule(rule));
    }
    cx.page.with::<ComputedStyleObject, _>(this, |style| {
        Declaration::Computed(style.element, style.subject.clone())
    })
}

fn read_only() -> Exception {
    Exception::no_modification_allowed("A computed style cannot be changed")
}

fn computed_value(cx: &Cx<'_>, element: NodeId, subject: Subject, property: &str) -> String {
    let pseudo = match subject {
        Subject::Element => None,
        Subject::Highlight(name) => {
            return stylesheets::highlights::computed(cx.page, element, &name, property);
        }
        Subject::Pseudo(pseudo) => Some(pseudo),
        Subject::ViewTransition(target) => {
            return crate::view_transitions::computed(cx.page, element, &target, property);
        }
        Subject::Nothing => return String::new(),
    };
    if pseudo.is_none()
        && cx.dom().may_have_svg_animations()
        && let Some(mut value) = crate::svg_motion::value(cx.page, element, property)
    {
        if matches!(
            property,
            "x" | "y" | "cx" | "cy" | "r" | "rx" | "ry" | "width" | "height" | "stroke-width"
        ) && value.parse::<f64>().is_ok()
        {
            value.push_str("px");
        }
        return value;
    }
    let inset = pseudo.is_none()
        && (property.starts_with("inset")
            || matches!(property, "left" | "right" | "top" | "bottom"));
    if let Some(value) =
        crate::layout::with_frame_layout(cx.page, element, |engine, tree, dom, node| {
            if pseudo.is_none()
                && let Some(id) = tree.box_of(node)
            {
                if inset && let Some(value) = tree.resolved_inset(id, property) {
                    return value;
                }
                match property {
                    "width" | "height" => {
                        let (w, h) = tree.used_size(id);
                        let value = if property == "width" { w } else { h };
                        return format!("{value}px");
                    }
                    "transform" | "transform-origin" | "perspective-origin" => {
                        if let Some(value) = tree.transform_value(id, property) {
                            return value;
                        }
                    }
                    _ => {}
                }
            }
            engine
                .computed_style(dom, node, pseudo)
                .map(|s| s.get(property))
                .unwrap_or_default()
        })
    {
        return value;
    }
    if inset
        && let Some(value) = crate::layout::with_measurement(cx.page, element, false, |tree, _| {
            tree.resolved_inset(tree.box_of(element)?, property)
        })
    {
        return value;
    }
    if pseudo.is_none()
        && matches!(
            property,
            "transform" | "transform-origin" | "perspective-origin"
        )
        && let Some(value) = crate::layout::with_measurement(cx.page, element, false, |tree, _| {
            tree.transform_value(tree.box_of(element)?, property)
        })
    {
        return value;
    }
    if pseudo.is_none()
        && matches!(property, "grid-template-rows" | "grid-template-columns")
        && let Some(value) = crate::layout::with_measurement(cx.page, element, false, |tree, _| {
            tree.used_grid_tracks(tree.box_of(element)?, property == "grid-template-columns")
        })
    {
        return value;
    }
    if pseudo.is_none()
        && matches!(property, "width" | "height")
        && let Some(dimension) =
            crate::layout::with_measurement(cx.page, element, false, |tree, _| {
                let (width, height) = tree.used_size(tree.box_of(element)?);
                Some(if property == "width" { width } else { height })
            })
    {
        return format!("{dimension}px");
    }
    stylesheets::computed_value(cx.page, element, pseudo, property)
}

/// The properties a computed style lists: every longhand, as long as its
/// element is in the document.
fn computed_names(cx: &Cx<'_>, element: NodeId, subject: Subject) -> &'static [&'static str] {
    let dom = cx.dom();
    let styled = dom.contains(element) && dom.is_connected(element);
    if styled && !matches!(subject, Subject::Nothing) {
        longhand_names()
    } else {
        &[]
    }
}

/// Move a block out of this page's bounded cache. Never hold a borrow
/// into the cache, element or DOM while a mutation can reenter JavaScript.
fn take_inline(cx: &Cx<'_>, element: NodeId) -> (String, InlineStyle) {
    let dom = cx.dom();
    let raw = dom.attr(element, "style").unwrap_or_default();
    if let Some((key, block)) = cx
        .page
        .styles
        .inline_declarations
        .borrow_mut()
        .remove(&element)
        && key == raw
    {
        return (key, block);
    }
    (raw.to_owned(), InlineStyle::parse(raw))
}

fn keep_inline(cx: &Cx<'_>, element: NodeId, key: String, block: InlineStyle) {
    if key.len() > 1024 || block.len() > 64 {
        return;
    }
    let mut cache = cx.page.styles.inline_declarations.borrow_mut();
    if cache.len() >= 1024 {
        cache.clear();
    }
    cache.insert(element, (key, block));
}

/// Reads from the declaration: `inline` sees the parsed `style` attribute,
/// `computed` answers for a computed style.
fn read<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    inline: impl FnOnce(&InlineStyle) -> R,
    computed: impl FnOnce(NodeId, Subject) -> R,
) -> Fallible<R> {
    Ok(match declaration(cx, this)? {
        Declaration::Inline(element) => {
            let (source, style) = take_inline(cx, element);
            let value = inline(&style);
            keep_inline(cx, element, source, style);
            value
        }
        Declaration::Rule(rule) => {
            inline(&InlineStyle::parse(&crate::cssom::declarations(cx, rule)?))
        }
        Declaration::Computed(element, subject) => computed(element, subject),
    })
}

/// Edits an inline style with `f`, which reports whether it changed
/// anything, and writes it back to the `style` attribute if so. A computed
/// style cannot be edited.
fn edit<R>(
    cx: &mut Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&mut InlineStyle) -> (bool, R),
) -> Fallible<R> {
    match declaration(cx, this)? {
        Declaration::Inline(element) => {
            let (source, mut style) = take_inline(cx, element);
            let (changed, result) = f(&mut style);
            if changed {
                let text = style.css_text();
                // Populate the cache before invoking mutation hooks. A
                // reentrant write can then replace, not be overwritten by,
                // the outer declaration.
                keep_inline(cx, element, text.clone(), style);
                let previous = cx.page.scripts.csp.cssom_write.replace(true);
                let write = element::set_attr(cx, element, "style", text);
                cx.page.scripts.csp.cssom_write.set(previous);
                write?;
            } else {
                keep_inline(cx, element, source, style);
            }
            Ok(result)
        }
        Declaration::Rule(rule) => {
            let mut style = InlineStyle::parse(&crate::cssom::declarations(cx, rule)?);
            let (changed, result) = f(&mut style);
            if changed {
                crate::cssom::set_declarations(cx, rule, style.css_text())?;
            }
            Ok(result)
        }
        Declaration::Computed(..) => Err(read_only()),
    }
}

fn set_value(
    cx: &mut Cx<'_>,
    this: ObjectId,
    property: &str,
    value: &str,
    important: bool,
) -> Fallible<()> {
    let page = cx.page;
    edit(cx, this, |style| {
        let mut cache = page.styles.inline_values.borrow_mut();
        (
            style.set_cached(property, value, important, Some(&mut cache)),
            (),
        )
    })
}

/// The CSS property a property attribute name refers to.
fn attribute_property(name: &str) -> Option<String> {
    idl_to_css_property(name)
}

impl web::ElementCSSInlineStyleImpl for Web {
    fn style(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        Ok(cx.page.alloc(InlineStyleObject { element: this }))
    }
}

impl web::CSSStyleDeclarationImpl for Web {
    fn css_text(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        read(cx, this, InlineStyle::css_text, |_, _| String::new())
    }

    fn set_css_text(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        edit(cx, this, |style| {
            *style = InlineStyle::parse(&value);
            (true, ())
        })
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        read(
            cx,
            this,
            |style| style.len() as u32,
            |element, subject| computed_names(cx, element, subject).len() as u32,
        )
    }

    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<String> {
        Ok(Self::indexed_get(cx, this, index)?.unwrap_or_default())
    }

    fn get_property_value(cx: &mut Cx<'_>, this: ObjectId, property: String) -> Fallible<String> {
        read(
            cx,
            this,
            |style| style.get(&property),
            |element, subject| computed_value(cx, element, subject, &property),
        )
    }

    fn get_property_priority(
        cx: &mut Cx<'_>,
        this: ObjectId,
        property: String,
    ) -> Fallible<String> {
        read(
            cx,
            this,
            |style| style.priority(&property).to_string(),
            |_, _| String::new(),
        )
    }

    fn set_property(
        cx: &mut Cx<'_>,
        this: ObjectId,
        property: String,
        value: String,
        priority: String,
    ) -> Fallible<()> {
        if matches!(declaration(cx, this)?, Declaration::Computed(..)) {
            return Err(read_only());
        }
        if !is_supported_property(&property) {
            return Ok(());
        }
        let important = priority.eq_ignore_ascii_case("important");
        if !priority.is_empty() && !important {
            return Ok(());
        }
        set_value(cx, this, &property, &value, important)
    }

    fn remove_property(cx: &mut Cx<'_>, this: ObjectId, property: String) -> Fallible<String> {
        edit(cx, this, |s| {
            let old = s.remove(&property);
            (!old.is_empty(), old)
        })
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<String>> {
        read(
            cx,
            this,
            |style| style.item(index as usize),
            |element, subject| {
                computed_names(cx, element, subject)
                    .get(index as usize)
                    .map(|name| name.to_string())
            },
        )
    }
}

impl web::CSSStylePropertiesImpl for Web {
    fn css_float(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        <Web as web::CSSStyleDeclarationImpl>::get_property_value(cx, this, "float".to_string())
    }

    fn set_css_float(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        set_value(cx, this, "float", &value, false)
    }

    fn named_get(cx: &mut Cx<'_>, this: ObjectId, name: &str) -> Fallible<Option<String>> {
        let Some(property) = attribute_property(name) else {
            return Ok(None);
        };
        <Web as web::CSSStyleDeclarationImpl>::get_property_value(cx, this, property).map(Some)
    }

    fn named_properties(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<Vec<String>> {
        // Property attributes live on the prototype in other engines; they
        // are not own properties of a style object.
        Ok(Vec::new())
    }

    fn named_set(cx: &mut Cx<'_>, this: ObjectId, name: &str, value: String) -> Fallible<()> {
        let Some(property) = attribute_property(name) else {
            return Ok(());
        };
        set_value(cx, this, &property, &value, false)
    }
}

impl web::CSSImpl for Web {
    fn supports(_cx: &mut Cx<'_>, property: String, value: String) -> Fallible<bool> {
        if property.trim() != property {
            return Ok(false);
        }
        Ok(catpaw_style::supports::supports_declaration(
            &property, &value,
        ))
    }

    fn supports_overload2(_cx: &mut Cx<'_>, condition_text: String) -> Fallible<bool> {
        Ok(catpaw_style::supports::supports(&condition_text))
    }

    fn escape(_cx: &mut Cx<'_>, ident: String) -> Fallible<String> {
        Ok(catpaw_style::supports::escape(&ident))
    }
}
