//! The CSSOM: `CSSStyleSheet`, its rules, `document.styleSheets`,
//! `adoptedStyleSheets` and the `sheet` of `<style>` and `<link>`.
//!
//! Stylo parses the sheet into an ordered rule tree. The sheet and
//! CSSOM objects share those entries, so subsequent writes reach the
//! style engine without changing a style element's text nodes. The
//! sheet of an element follows the element's text: when that changes, the
//! rules are parsed afresh and script's edits are gone, as in browsers,
//! where a new sheet replaces the old one.
//!
//! Constructed sheets adopted by the document apply after the document's
//! own. Each shadow root applies its own scoped and adopted sheets.
//!
//! Mutable style declarations and grouping rules share stable entries.
//! Imported child stylesheets still require separate resource handling.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::{Rc, Weak};

use catpaw_dom::{Dom, NodeId, NodeKind};
use catpaw_js::{Exception, Fallible, ObjectId, PromiseRef, Value};
use catpaw_style::cssom::{self, Rule, STYLE_RULE};
use url::Url;

use crate::generated::{self as web, CSSStyleSheetInit, InterfaceId, MediaListOrString};
use crate::page::{Cx, PageState};
use crate::{Web, platform_object, stylesheets};

/// A reference survives removal. Parents are weak so a retained child
/// cannot create a cycle with its enclosing rule.
struct RuleEntry {
    rule: RefCell<Rule>,
    children: RefCell<Vec<Rc<RuleEntry>>>,
    parent: RefCell<Weak<RuleEntry>>,
    wrapper: Cell<Option<ObjectId>>,
    imported: Cell<Option<ObjectId>>,
}

impl RuleEntry {
    fn new(mut rule: Rule, parent: Weak<Self>) -> Rc<Self> {
        let nested = std::mem::take(&mut rule.children);
        Rc::new_cyclic(move |weak| Self {
            rule: RefCell::new(rule),
            children: RefCell::new(
                nested
                    .into_iter()
                    .map(|r| Self::new(r, weak.clone()))
                    .collect(),
            ),
            parent: RefCell::new(parent),
            wrapper: Cell::new(None),
            imported: Cell::new(None),
        })
    }

    fn write(&self, out: &mut String) {
        let rule = self.rule.borrow();
        let Some(head) = &rule.header else {
            out.push_str(&rule.css_text);
            return;
        };
        out.push_str(head);
        out.push_str(" {");
        if let Some(declarations) = rule.declarations.as_deref().filter(|s| !s.is_empty()) {
            out.push(' ');
            out.push_str(declarations);
        }
        let children = self.children.borrow();
        for child in children.iter() {
            out.push_str("\n  ");
            child.write(out);
        }
        if head.starts_with("@position-try ") {
            out.push(' ');
        } else if !children.is_empty() || rule.selector_text.is_none() {
            out.push('\n');
        } else if rule.declarations.as_deref().is_some_and(|s| !s.is_empty()) {
            out.push(' ');
        }
        out.push('}');
    }

    fn text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn parent(&self) -> Option<Rc<Self>> {
        self.parent.borrow().upgrade()
    }
}
pub struct SheetObject {
    origin_clean: bool,
    import_owner: Option<(ObjectId, Weak<RuleEntry>)>,
    resource: Option<Rc<stylesheets::imports::Child>>,
    /// The `<style>` or `<link>` the sheet belongs to; none when constructed.
    owner: Option<NodeId>,
    constructed: bool,
    base_url: Option<Url>,
    rules: Vec<Rc<RuleEntry>>,
    media: Vec<String>,
    disabled: bool,
    href: Option<String>,
    title: Option<String>,
    /// For an element's sheet: a hash of the text the rules came from.
    source_hash: u64,
    media_object: Option<ObjectId>,
}
platform_object!(
    SheetObject,
    |_s| InterfaceId::CSSStyleSheet,
    pinned = |s| s
        .rules
        .iter()
        .filter_map(|entry| entry.imported.get())
        .collect()
);

impl SheetObject {
    fn set_rules(&mut self, rules: Vec<Rule>) {
        self.rules = rules
            .into_iter()
            .map(|r| RuleEntry::new(r, Weak::new()))
            .collect();
    }

    /// The sheet's text for the style engine.
    fn text(&self) -> String {
        let mut out = String::new();
        for entry in &self.rules {
            entry.write(&mut out);
            out.push('\n');
        }
        out
    }

    fn constructed(&self) -> bool {
        self.constructed
    }
}

pub struct RuleObject {
    sheet: ObjectId,
    entry: Rc<RuleEntry>,
    kind: u16,
    group: bool,
}
platform_object!(
    RuleObject,
    |r| if r.kind == STYLE_RULE {
        InterfaceId::CSSStyleRule
    } else if r.group {
        InterfaceId::CSSGroupingRule
    } else {
        InterfaceId::CSSRule
    },
    pinned = |r| vec![r.sheet]
);

pub struct RuleListObject {
    sheet: ObjectId,
    parent: Option<Rc<RuleEntry>>,
}
platform_object!(
    RuleListObject,
    |_r| InterfaceId::CSSRuleList,
    pinned = |r| vec![r.sheet]
);

pub struct SheetListObject {
    root: NodeId,
}
platform_object!(SheetListObject, StyleSheetList);

pub struct MediaListObject {
    sheet: ObjectId,
    group: Option<Rc<RuleEntry>>,
}
platform_object!(MediaListObject, MediaList);

fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Runs `f` on a sheet, first bringing an element's sheet in line with the
/// element's current text.
fn sheet<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut SheetObject) -> R) -> Fallible<R> {
    let owner = cx
        .page
        .try_with::<SheetObject, _>(this, |s| s.owner)
        .flatten();
    if let Some(owner) = owner {
        let text = {
            let dom = cx.dom();
            element_sheet_text(cx.page, &dom, owner)
        };
        if let Some(text) = text {
            sync_element_sheet(cx.page, this, &text);
        }
    }
    cx.page.with::<SheetObject, _>(this, f)
}

fn parse_media(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return vec![];
    }
    catpaw_style::MediaQueryList::parse(text).queries()
}

/// Whether `element` owns a sheet: a CSS `<style>`, or a `<link>` whose
/// sheet has loaded; and that sheet's text.
fn element_sheet_text(page: &PageState, dom: &Dom, element: NodeId) -> Option<String> {
    let el = dom.element(element)?;
    if !el.is_html() {
        return None;
    }
    match &*el.name.local {
        "style" => {
            let is_css = el.attr("type").is_none_or(|t| {
                let t = t.trim();
                t.is_empty() || t.eq_ignore_ascii_case("text/css")
            });
            is_css.then(|| crate::element::child_text_content(dom, element))
        }
        "link" => stylesheets::loaded_link_text(page, element).map(|t| t.to_string()),
        _ => None,
    }
}

/// The sheet object of an element, made on first use. The object stays
/// pinned for the page's lifetime: an element owns its sheet.
pub(crate) fn sheet_of_element(cx: &mut Cx<'_>, element: NodeId) -> Option<ObjectId> {
    let known = cx.page.styles.sheet_objects.borrow().get(&element).copied();
    let (text, href, title, media, is_connected) = {
        let dom = cx.dom();
        let text = element_sheet_text(cx.page, &dom, element)?;
        let el = dom.element(element)?;
        let href = (&*el.name.local == "link")
            .then(|| stylesheets::link_url(cx.page, element).map(|u| u.to_string()))
            .flatten();
        (
            text,
            href,
            el.attr("title")
                .filter(|v| !v.is_empty())
                .map(str::to_string),
            el.attr("media").map(parse_media).unwrap_or_default(),
            dom.is_connected(element)
                || cx
                    .page
                    .frames
                    .document_owner(dom.shadow_including_root(element))
                    .is_some(),
        )
    };
    if !is_connected {
        return None;
    }
    if let Some(id) = known {
        sync_element_sheet(cx.page, id, &text);
        return Some(id);
    }
    let base_url = crate::stylesheets::link_url(cx.page, element)
        .unwrap_or_else(|| cx.page.url.borrow().clone());
    let mut object = SheetObject {
        origin_clean: crate::stylesheets::origin_clean(cx.page, element),
        import_owner: None,
        resource: None,
        owner: Some(element),
        constructed: false,
        base_url: Some(base_url.clone()),
        rules: Vec::new(),
        media,
        disabled: false,
        href,
        title,
        source_hash: hash_text(&text),
        media_object: None,
    };
    object.set_rules(cssom::parse_rules(&text, Some(&base_url), true));
    let id = cx.page.alloc(object);
    cx.pin(id);
    cx.page
        .styles
        .sheet_objects
        .borrow_mut()
        .insert(element, id);
    Some(id)
}

/// A detached sheet can still be referenced by script, but a subsequent
/// insertion of the element must create a new sheet and a new rule list.
pub(crate) fn detach_sheet(page: &PageState, node: NodeId) {
    let Some(id) = page.styles.sheet_objects.borrow_mut().remove(&node) else {
        return;
    };
    let _ = page.with::<SheetObject, _>(id, |s| s.owner = None);
    crate::event_loop::queue_task(page, "release stylesheet", move |cx| cx.unpin(id));
    changed(page);
}

/// Re-parses an element's sheet when the element's text has changed.
pub(crate) fn sync_element_sheet(page: &PageState, id: ObjectId, text: &str) {
    let hash = hash_text(text);
    let _ = page.with::<SheetObject, _>(id, |s| {
        if s.source_hash != hash {
            s.source_hash = hash;
            for entry in &s.rules {
                if let Some(id) = entry.imported.get() {
                    crate::event_loop::queue_task(page, "release prior import", move |cx| {
                        cx.unpin(id)
                    });
                }
            }
            let rules = cssom::parse_rules(text, s.base_url.as_ref(), true);
            s.set_rules(rules);
        }
    });
}

/// What the style engine should see of an element's sheet, once script
/// has a sheet object for it: `None` when the sheet is disabled.
pub(crate) fn engine_view(page: &PageState, id: ObjectId) -> Option<(Vec<String>, String)> {
    page.with::<SheetObject, _>(id, |s| (!s.disabled).then(|| (s.media.clone(), s.text())))
        .ok()
        .flatten()
}

/// The elements whose sheets `styleSheets` lists, in tree order.
fn sheet_owners(page: &PageState, dom: &Dom, root: NodeId) -> Vec<NodeId> {
    dom.descendants(root)
        .filter(|&n| element_sheet_text(page, dom, n).is_some())
        .collect()
}

fn rule_object(cx: &mut Cx<'_>, sheet_id: ObjectId, entry: Rc<RuleEntry>) -> ObjectId {
    if let Some(id) = entry.wrapper.get()
        && cx
            .page
            .try_with::<RuleObject, _>(id, |o| Rc::ptr_eq(&entry, &o.entry))
            == Some(true)
    {
        return id;
    }
    let rule = entry.rule.borrow();
    let kind = rule.kind;
    let group = rule.header.is_some()
        && !matches!(rule.kind, 7 | 8)
        && !rule
            .header
            .as_deref()
            .is_some_and(|h| h.starts_with("@position-try "));
    drop(rule);
    cx.pin(sheet_id);
    let id = cx.page.alloc(RuleObject {
        sheet: sheet_id,
        entry: entry.clone(),
        kind,
        group,
    });
    entry.wrapper.set(Some(id));
    id
}

fn rule_entry(cx: &Cx<'_>, this: ObjectId) -> Fallible<(ObjectId, Rc<RuleEntry>)> {
    cx.page
        .with::<RuleObject, _>(this, |r| (r.sheet, r.entry.clone()))
}

pub fn group_rules(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
    let (sheet, parent) = rule_entry(cx, this)?;
    cx.pin(sheet);
    Ok(cx.page.alloc(RuleListObject {
        sheet,
        parent: Some(parent),
    }))
}

pub fn scope_bound(cx: &Cx<'_>, this: ObjectId, end: bool) -> Fallible<Option<String>> {
    let (_, entry) = rule_entry(cx, this)?;
    let rule = entry.rule.borrow();
    let bounds = rule
        .scope
        .as_ref()
        .ok_or_else(|| Exception::type_error("Expected a CSSScopeRule"))?;
    Ok(if end {
        bounds.1.clone()
    } else {
        bounds.0.clone()
    })
}

pub fn condition_text(cx: &Cx<'_>, this: ObjectId) -> Fallible<String> {
    let (_, entry) = rule_entry(cx, this)?;
    let rule = entry.rule.borrow();
    Ok(rule
        .header
        .as_deref()
        .and_then(|s| s.split_once(' '))
        .map_or("", |(_, v)| v)
        .to_owned())
}

pub fn rule_name(page: &PageState, id: ObjectId) -> Option<&'static str> {
    page.try_with::<RuleObject, _>(id, |r| {
        let data = r.entry.rule.borrow();
        if data.import.is_some() {
            return Some("CSSImportRule");
        }
        if data.view_transition.is_some() {
            return Some("CSSViewTransitionRule");
        }
        if data.property.is_some() {
            return Some("CSSPropertyRule");
        }
        if data.kind == 5 {
            return Some("CSSFontFaceRule");
        }
        if data.kind == 6 {
            return Some("CSSPageRule");
        }
        if data.kind == 7 {
            return Some("CSSKeyframesRule");
        }
        if data.kind == 8 {
            return Some("CSSKeyframeRule");
        }
        if data.kind == 11 {
            return Some("CSSCounterStyleRule");
        }
        match data.header.as_deref()?.split_whitespace().next()? {
            "@position-try" => Some("CSSPositionTryRule"),
            "@media" => Some("CSSMediaRule"),
            "@supports" => Some("CSSSupportsRule"),
            "@container" => Some("CSSContainerRule"),
            "@layer" => Some("CSSLayerBlockRule"),
            "@scope" => Some("CSSScopeRule"),
            "@starting-style" => Some("CSSStartingStyleRule"),
            _ => None,
        }
    })
    .flatten()
}

pub fn property_descriptor(cx: &Cx<'_>, this: ObjectId, name: &str) -> Fallible<catpaw_js::Value> {
    use catpaw_js::Value;
    let (_, entry) = rule_entry(cx, this)?;
    let rule = entry.rule.borrow();
    let data = rule
        .property
        .as_deref()
        .ok_or_else(|| Exception::type_error("Expected CSSPropertyRule"))?;
    Ok(match name {
        "name" => Value::String(data.name.clone()),
        "syntax" => Value::String(data.syntax.clone()),
        "inherits" => Value::Bool(data.inherits),
        "initialValue" => data
            .initial_value
            .clone()
            .map_or(Value::Null, Value::String),
        _ => Value::Undefined,
    })
}

pub fn keyframe_at(cx: &mut Cx<'_>, this: ObjectId, index: usize) -> Fallible<Option<ObjectId>> {
    let (sheet, entry) = rule_entry(cx, this)?;
    let selected = entry.children.borrow().get(index).cloned();
    Ok(selected.map(|child| rule_object(cx, sheet, child)))
}

pub fn keyframe_operation(
    cx: &mut Cx<'_>,
    this: ObjectId,
    op: &str,
    value: Option<String>,
) -> Fallible<catpaw_js::Value> {
    use catpaw_js::Value;
    let (id, entry) = rule_entry(cx, this)?;
    let kind = entry.rule.borrow().kind;
    if let Some(data) = entry.rule.borrow().view_transition.as_ref() {
        return match op {
            "navigation" => Ok(Value::String(data.0.clone())),
            "types" => Ok(Value::Array(
                data.1.iter().cloned().map(Value::String).collect(),
            )),
            _ => Err(Exception::type_error(
                "Invalid view transition rule receiver",
            )),
        };
    }
    if let Some(name) = entry
        .rule
        .borrow()
        .header
        .as_deref()
        .and_then(|h| h.strip_prefix("@position-try "))
    {
        return match op {
            "try-name" => Ok(Value::String(name.to_owned())),
            "try-style" => Ok(Value::Object(crate::rule_style(cx, this))),
            _ => Err(Exception::type_error("Invalid position try rule receiver")),
        };
    }
    match (kind, op) {
        (7, "rules") => return group_rules(cx, this).map(Value::Object),
        (6 | 8, "style") => return Ok(Value::Object(crate::rule_style(cx, this))),
        (6, "page-selector") => {
            let mut rule = entry.rule.borrow_mut();
            if let Some(value) = value
                && let Ok(parsed) = cssom::parse_rule(&format!("@page {value} {{}}"), None)
                && parsed.kind == 6
            {
                rule.header = parsed.header;
                rule.selector_text = parsed.selector_text;
                changed(cx.page);
            }
            return Ok(Value::String(
                rule.selector_text.clone().unwrap_or_default(),
            ));
        }
        (8, "selector") => {
            let mut rule = entry.rule.borrow_mut();
            if let Some(text) = value {
                let key = cssom::key_text(&text)
                    .ok_or_else(|| Exception::syntax("Invalid keyframe selector"))?;
                rule.selector_text = Some(key.clone());
                rule.header = Some(key);
                changed(cx.page);
            }
            return Ok(Value::String(
                rule.selector_text.clone().unwrap_or_default(),
            ));
        }
        (7, "name") => {
            if let Some(name) = value {
                let escaped = cssom::serialize_animation_name(&name);
                entry.rule.borrow_mut().header = Some(format!("@keyframes {escaped}"));
                changed(cx.page);
            }
            return Ok(Value::String(
                cssom::parse_animation_name(&condition_text(cx, this)?).unwrap_or_default(),
            ));
        }
        (7, "append") => {
            let base = sheet(cx, id, |s| s.base_url.clone())?;
            let input = value.unwrap_or_default();
            if !cssom::single_keyframe(&input) {
                return Ok(Value::Undefined);
            }
            let wrapped = format!("@keyframes temporary {{ {input} }}");
            if let Ok(mut group) = cssom::parse_rule(&wrapped, base.as_ref())
                && group.children.len() == 1
            {
                let child = group.children.remove(0);
                entry
                    .children
                    .borrow_mut()
                    .push(RuleEntry::new(child, Rc::downgrade(&entry)));
                changed(cx.page);
            }
        }
        (7, "find" | "delete") => {
            let pos = cssom::key_text(value.as_deref().unwrap_or_default()).and_then(|key| {
                entry
                    .children
                    .borrow()
                    .iter()
                    .rposition(|rule| rule.rule.borrow().selector_text.as_ref() == Some(&key))
            });
            if op == "find" {
                let selected = pos.and_then(|i| entry.children.borrow().get(i).cloned());
                return Ok(selected.map_or(Value::Null, |v| Value::Object(rule_object(cx, id, v))));
            }
            if let Some(index) = pos {
                delete_group_rule(cx, this, index as u32)?;
            }
        }
        _ => return Err(Exception::type_error("Invalid keyframe receiver")),
    }
    Ok(Value::Undefined)
}

pub fn font_descriptor(
    cx: &mut Cx<'_>,
    this: ObjectId,
    key: &str,
    value: Option<&str>,
) -> Fallible<String> {
    let (_, entry) = rule_entry(cx, this)?;
    let (old, edited) = entry
        .rule
        .borrow_mut()
        .font_descriptor(key, value, &cx.page.base_url())
        .ok_or_else(|| Exception::type_error("Expected a font face rule"))?;
    if edited {
        changed(cx.page);
    }
    Ok(old)
}

pub fn counter_descriptor(
    cx: &mut Cx<'_>,
    this: ObjectId,
    key: &str,
    value: Option<&str>,
) -> Fallible<String> {
    let (_, entry) = rule_entry(cx, this)?;
    let (text, mutated) = entry
        .rule
        .borrow_mut()
        .counter_descriptor(key, value)
        .ok_or_else(|| Exception::type_error("Expected a counter style rule"))?;
    if mutated {
        changed(cx.page);
    }
    Ok(text)
}

pub fn insert_group_rule(
    cx: &mut Cx<'_>,
    this: ObjectId,
    text: String,
    index: u32,
) -> Fallible<u32> {
    let (id, entry) = rule_entry(cx, this)?;
    let base = sheet(cx, id, |s| s.base_url.clone())?;
    let position = index as usize;
    if position > entry.children.borrow().len() {
        return Err(Exception::index_size("Rule index out of range"));
    }
    let parsed = cssom::parse_rule(&text, base.as_ref())
        .map_err(|_| Exception::syntax("Invalid CSS rule"))?;
    if matches!(parsed.kind, 3 | 10) {
        return Err(Exception::hierarchy_request(
            "Cannot nest import or namespace rules",
        ));
    }
    let mut depth = 0;
    let mut ancestor = entry.parent();
    while let Some(p) = ancestor {
        depth += 1;
        ancestor = p.parent();
    }
    if depth >= 128 {
        return Err(Exception::not_supported("Nested CSS limit exceeded"));
    }
    entry
        .children
        .borrow_mut()
        .insert(position, RuleEntry::new(parsed, Rc::downgrade(&entry)));
    changed(cx.page);
    Ok(index)
}

pub fn delete_group_rule(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<()> {
    let (_, entry) = rule_entry(cx, this)?;
    let mut rules = entry.children.borrow_mut();
    if index as usize >= rules.len() {
        return Err(Exception::index_size("Rule index out of range"));
    }
    let removed = rules.remove(index as usize);
    *removed.parent.borrow_mut() = Weak::new();
    changed(cx.page);
    Ok(())
}

pub(crate) fn declarations(cx: &Cx<'_>, this: ObjectId) -> Fallible<String> {
    let (_, entry) = rule_entry(cx, this)?;
    let text = entry.rule.borrow().declarations.clone().unwrap_or_default();
    Ok(text)
}

pub(crate) fn set_declarations(cx: &Cx<'_>, this: ObjectId, text: String) -> Fallible<()> {
    let (_, entry) = rule_entry(cx, this)?;
    let restricted = entry
        .rule
        .borrow()
        .header
        .as_deref()
        .is_some_and(|h| h.starts_with("@position-try "));
    let text = if restricted {
        // Parse edits in the at-rule's descriptor context. This applies the
        // same allowed property set to cssText and individual writes.
        cssom::parse_rule(&format!("@position-try --style {{ {text} }}"), None)
            .ok()
            .and_then(|rule| rule.declarations)
            .unwrap_or_default()
    } else {
        text
    };
    entry.rule.borrow_mut().declarations = Some(text);
    changed(cx.page);
    Ok(())
}
fn changed(page: &PageState) {
    page.styles.edits.set(page.styles.edits.get() + 1);
}

/// Follow a live import entry, not an index that another insertion
/// could have shifted. A detached child retains its own rules.
fn import_parent(cx: &Cx<'_>, id: ObjectId) -> Fallible<Option<(ObjectId, Rc<RuleEntry>)>> {
    let Some((parent, weak)) = sheet(cx, id, |s| s.import_owner.clone())? else {
        return Ok(None);
    };
    let Some(rule) = weak.upgrade() else {
        return Ok(None);
    };
    let live = cx
        .page
        .try_with::<SheetObject, _>(parent, |s| s.rules.iter().any(|r| Rc::ptr_eq(r, &rule)))
        .unwrap_or(false);
    Ok(live.then_some((parent, rule)))
}

pub(crate) fn import_disabled(page: &PageState, id: ObjectId) -> bool {
    page.try_with::<SheetObject, _>(id, |s| {
        s.disabled || !stylesheets::media_applies(page, Some(&s.media.join(", ")))
    })
    .unwrap_or(false)
}

pub(crate) fn complete_import(page: &PageState, id: ObjectId, asset: &stylesheets::imports::Asset) {
    let _ = page.with::<SheetObject, _>(id, |s| {
        s.origin_clean = asset.clean;
        s.base_url = Some(asset.base.clone());
        s.href = Some(asset.base.to_string());
        s.source_hash = hash_text(&asset.text);
        // The CSSOM of a non-origin-clean child must never contain a
        // script-readable copy of the response.
        if asset.clean {
            s.set_rules(cssom::parse_rules(&asset.text, Some(&asset.base), true));
        }
    });
}

fn import_resource(
    page: &PageState,
    s: &SheetObject,
    entry: &Rc<RuleEntry>,
    href: &str,
) -> Option<Rc<stylesheets::imports::Child>> {
    if !s.rules.iter().any(|r| Rc::ptr_eq(r, entry)) {
        return None;
    }
    let group = if let Some(source) = &s.resource {
        source.nested.clone()
    } else {
        stylesheets::imports::children(page, s.owner?)?
    };
    let occurrence = s
        .rules
        .iter()
        .take_while(|r| !Rc::ptr_eq(r, entry))
        .filter(|r| {
            r.rule
                .borrow()
                .import
                .as_ref()
                .is_some_and(|m| m.enabled && m.href == href)
        })
        .count();
    group.find(href, occurrence)
}
/// Lazy object creation keeps the source of a child out of the parent.
/// Match occurrences, so duplicate URLs in a sheet remain independent.
pub fn import_property(cx: &mut Cx<'_>, this: ObjectId, name: &str) -> Fallible<Value> {
    let (parent, entry) = rule_entry(cx, this)?;
    let meta = entry
        .rule
        .borrow()
        .import
        .clone()
        .ok_or_else(|| Exception::type_error("Expected CSSImportRule"))?;
    let optional = |value: Option<String>| value.map_or(Value::Null, Value::String);
    match name {
        "href" => return Ok(Value::String(meta.href)),
        "layerName" => return Ok(optional(meta.layer)),
        "supportsText" => return Ok(optional(meta.supports)),
        "media" | "styleSheet" => {}
        _ => return Err(Exception::type_error("Unknown import member")),
    }
    let mut child = entry.imported.get();
    if child.is_none() && meta.enabled {
        let resource = sheet(cx, parent, |s| {
            import_resource(cx.page, s, &entry, &meta.href)
        })?;
        if let Some(resource) = resource {
            let id = cx.page.alloc(SheetObject {
                origin_clean: false,
                import_owner: Some((parent, Rc::downgrade(&entry))),
                owner: None,
                constructed: false,
                base_url: Some(resource.href.clone()),
                media: parse_media(&meta.media),
                rules: Vec::new(),
                title: None,
                disabled: false,
                href: Some(resource.href.to_string()),
                source_hash: 0,
                media_object: None,
                resource: Some(resource.clone()),
            });
            cx.pin(id);
            if let Some(asset) = resource.asset.borrow().as_ref() {
                complete_import(cx.page, id, asset);
            }
            resource.object.set(Some(id));
            entry.imported.set(Some(id));
            child = Some(id);
        }
    }
    if name == "media" {
        if let Some(id) = child {
            return <Web as web::StyleSheetImpl>::media(cx, id).map(Value::Object);
        }
        return Ok(Value::Object(cx.page.alloc(MediaListObject {
            sheet: parent,
            group: Some(entry),
        })));
    }
    // A media list can exist before a fetched sheet arrives. Inline
    // data URLs already have a sheet identity at insertion. The response
    // still decides origin cleanliness and permission to read its rules.
    if let Some(id) = child
        && sheet(cx, id, |s| {
            s.resource
                .as_ref()
                .is_some_and(|r| r.href.scheme() != "data" && r.asset.borrow().is_none())
        })?
    {
        return Ok(Value::Null);
    }
    Ok(child.map_or(Value::Null, Value::Object))
}

fn reload_imports(cx: &Cx<'_>, id: ObjectId) -> Fallible<()> {
    let info = sheet(cx, id, |s| Some((s.owner?, s.base_url.clone()?, s.text())))?;
    let Some((node, base, text)) = info else {
        return Ok(());
    };
    let Some(original) = element_sheet_text(cx.page, &cx.dom(), node) else {
        return Ok(());
    };
    stylesheets::imports::forget(cx.page, node);
    if let Some(rules) = stylesheets::imports::Rules::parse(&text, &base) {
        crate::scripting::block_load(cx.page);
        stylesheets::imports::start(
            cx.page,
            node,
            &base,
            original.into(),
            rules,
            stylesheets::imports::Owner::Style { blocking: false },
        );
    }
    Ok(())
}

fn require_constructed(cx: &Cx<'_>, this: ObjectId) -> Fallible<()> {
    if sheet(cx, this, |s| s.constructed())? {
        Ok(())
    } else {
        Err(Exception::not_allowed(
            "Can't call this method on non-constructed CSSStyleSheets.",
        ))
    }
}

// ---------------------------------------------------------------- bindings

impl web::StyleSheetImpl for Web {
    fn type_(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<String> {
        Ok("text/css".to_string())
    }

    fn href(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<String>> {
        sheet(cx, this, |s| s.href.clone())
    }

    fn owner_node(
        cx: &mut Cx<'_>,
        this: ObjectId,
    ) -> Fallible<Option<web::ElementOrProcessingInstruction>> {
        Ok(sheet(cx, this, |s| s.owner)?.map(web::ElementOrProcessingInstruction::Element))
    }

    fn parent_style_sheet(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        Ok(import_parent(cx, this)?.map(|(parent, _)| parent))
    }

    fn title(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<String>> {
        sheet(cx, this, |s| s.title.clone())
    }

    fn media(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        if let Some(id) = sheet(cx, this, |s| s.media_object)? {
            return Ok(id);
        }
        let id = cx.page.alloc(MediaListObject {
            sheet: this,
            group: None,
        });
        cx.pin(id);
        sheet(cx, this, |s| s.media_object = Some(id))?;
        Ok(id)
    }

    fn disabled(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        sheet(cx, this, |s| s.disabled)
    }

    fn set_disabled(cx: &mut Cx<'_>, this: ObjectId, value: bool) -> Fallible<()> {
        let owner = sheet(cx, this, |s| {
            s.disabled = value;
            s.owner
        })?;
        if !value
            && let Some(el) = owner
            && (cx.dom().is_html_element(el, "link") || cx.dom().is_html_element(el, "style"))
        {
            stylesheets::enable(cx.page, el);
        }
        changed(cx.page);
        Ok(())
    }
}

fn require_clean(cx: &Cx<'_>, id: ObjectId) -> Fallible<()> {
    if sheet(cx, id, |s| s.origin_clean)? {
        Ok(())
    } else {
        Err(Exception::security(
            "Cross-origin stylesheet rules are not accessible",
        ))
    }
}

impl web::CSSStyleSheetImpl for Web {
    fn constructor(cx: &mut Cx<'_>, options: CSSStyleSheetInit) -> Fallible<ObjectId> {
        let document_url = cx.page.url.borrow().clone();
        let base_url = match options.base_url {
            Some(text) => Some(document_url.join(&text).map_err(|_| {
                Exception::not_allowed(format!("The base URL `{text}` is not valid"))
            })?),
            None => Some(document_url),
        };
        let media = match options.media {
            MediaListOrString::String(text) => parse_media(&text),
            MediaListOrString::MediaList(list) => {
                let owner = cx.page.with::<MediaListObject, _>(list, |m| m.sheet)?;
                sheet(cx, owner, |s| s.media.clone())?
            }
        };
        Ok(cx.page.alloc(SheetObject {
            origin_clean: true,
            import_owner: None,
            resource: None,
            owner: None,
            constructed: true,
            base_url,
            rules: Vec::new(),
            media,
            disabled: options.disabled,
            href: None,
            title: None,
            source_hash: 0,
            media_object: None,
        }))
    }

    fn owner_rule(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        Ok(import_parent(cx, this)?.map(|(parent, rule)| rule_object(cx, parent, rule)))
    }

    fn css_rules(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        require_clean(cx, this)?;
        cx.pin(this);
        Ok(cx.page.alloc(RuleListObject {
            sheet: this,
            parent: None,
        }))
    }

    fn rules(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        Self::css_rules(cx, this)
    }

    /// <https://drafts.csswg.org/cssom/#dom-cssstylesheet-insertrule>
    fn insert_rule(cx: &mut Cx<'_>, this: ObjectId, rule: String, index: u32) -> Fallible<u32> {
        require_clean(cx, this)?;
        let (len, base) = sheet(cx, this, |s| (s.rules.len(), s.base_url.clone()))?;
        let index = index as usize;
        if index > len {
            return Err(Exception::index_size(
                "The index provided is larger than the maximum index.",
            ));
        }
        let parsed = cssom::parse_rule(&rule, base.as_ref())
            .map_err(|e| Exception::syntax(format!("Failed to parse the rule '{rule}': {e}")))?;
        if parsed.kind == cssom::IMPORT_RULE && sheet(cx, this, |s| s.constructed())? {
            return Err(Exception::syntax(
                "@import rules are not allowed in constructed style sheets.",
            ));
        }
        let import = parsed.kind == cssom::IMPORT_RULE;
        // Imports precede namespace and ordinary rules. Leading named
        // layer statements can precede an import.
        let order = sheet(cx, this, |s| {
            let before = |r: &Rule| {
                r.kind == cssom::IMPORT_RULE
                    || (r.header.is_none() && r.css_text.starts_with("@layer "))
            };
            if import {
                !s.rules[..index].iter().all(|r| before(&r.rule.borrow()))
            } else if parsed.kind == 10 {
                s.rules[..index].iter().any(|r| {
                    let a = r.rule.borrow();
                    !before(&a) && a.kind != 10
                }) || s.rules[index..]
                    .iter()
                    .any(|r| r.rule.borrow().kind == cssom::IMPORT_RULE)
            } else {
                !before(&parsed)
                    && s.rules[index..]
                        .iter()
                        .any(|r| matches!(r.rule.borrow().kind, cssom::IMPORT_RULE | 10))
            }
        })?;
        if order {
            return Err(Exception::hierarchy_request(
                "Rule violates stylesheet order",
            ));
        }
        sheet(cx, this, |s| {
            s.rules.insert(index, RuleEntry::new(parsed, Weak::new()));
        })?;
        if import {
            reload_imports(cx, this)?;
        }
        changed(cx.page);
        Ok(index as u32)
    }

    fn delete_rule(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<()> {
        require_clean(cx, this)?;
        let removed = sheet(cx, this, |s| {
            let index = index as usize;
            let entry = s.rules.get(index)?;
            if let Some(info) = entry.rule.borrow().import.as_ref()
                && let Some(resource) = import_resource(cx.page, s, entry, &info.href)
            {
                resource.detached.set(true);
            }
            Some(s.rules.remove(index))
        })?;
        let Some(removed) = removed else {
            return Err(Exception::index_size(
                "The index provided is larger than the maximum index.",
            ));
        };
        if let Some(id) = removed.imported.get() {
            cx.unpin(id);
        }
        changed(cx.page);
        Ok(())
    }

    fn replace(cx: &mut Cx<'_>, this: ObjectId, text: String) -> Fallible<PromiseRef> {
        let promise = cx.script.new_promise();
        match Self::replace_sync(cx, this, text) {
            Ok(()) => cx.script.resolve_promise(&promise, Value::Object(this)),
            Err(e) => cx.script.reject_promise(&promise, e),
        }
        Ok(promise)
    }

    fn replace_sync(cx: &mut Cx<'_>, this: ObjectId, text: String) -> Fallible<()> {
        require_constructed(cx, this)?;
        let base = sheet(cx, this, |s| s.base_url.clone())?;
        let rules = cssom::parse_rules(&text, base.as_ref(), false);
        sheet(cx, this, |s| s.set_rules(rules))?;
        changed(cx.page);
        Ok(())
    }

    fn add_rule(
        cx: &mut Cx<'_>,
        this: ObjectId,
        selector: String,
        style: String,
        index: Option<u32>,
    ) -> Fallible<i32> {
        let index = match index {
            Some(i) => i,
            None => sheet(cx, this, |s| s.rules.len() as u32)?,
        };
        Self::insert_rule(cx, this, format!("{selector} {{ {style} }}"), index)?;
        Ok(-1)
    }

    fn remove_rule(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<()> {
        Self::delete_rule(cx, this, index)
    }
}

impl web::CSSRuleListImpl for Web {
    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<ObjectId>> {
        let (id, parent) = cx
            .page
            .with::<RuleListObject, _>(this, |l| (l.sheet, l.parent.clone()))?;
        let entry = if let Some(parent) = parent {
            parent.children.borrow().get(index as usize).cloned()
        } else {
            sheet(cx, id, |s| s.rules.get(index as usize).cloned())?
        };
        Ok(entry.map(|e| rule_object(cx, id, e)))
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        let (id, parent) = cx
            .page
            .with::<RuleListObject, _>(this, |l| (l.sheet, l.parent.clone()))?;
        if let Some(parent) = parent {
            return Ok(parent.children.borrow().len() as u32);
        }
        sheet(cx, id, |s| s.rules.len() as u32)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<ObjectId>> {
        Self::item(cx, this, index)
    }
}

impl web::CSSRuleImpl for Web {
    fn css_text(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        Ok(rule_entry(cx, this)?.1.text())
    }

    /// Setting `cssText` does nothing, as the specification says.
    fn set_css_text(_cx: &mut Cx<'_>, _this: ObjectId, _value: String) -> Fallible<()> {
        Ok(())
    }

    fn parent_rule(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        let (id, entry) = rule_entry(cx, this)?;
        Ok(entry.parent().map(|parent| rule_object(cx, id, parent)))
    }

    fn parent_style_sheet(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        let (id, mut entry) = rule_entry(cx, this)?;
        while let Some(parent) = entry.parent() {
            entry = parent;
        }
        sheet(cx, id, |s| {
            s.rules.iter().any(|r| Rc::ptr_eq(r, &entry)).then_some(id)
        })
    }

    fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u16> {
        cx.page.with::<RuleObject, _>(this, |r| r.kind)
    }
}

impl web::CSSStyleRuleImpl for Web {
    fn selector_text(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        Ok(rule_entry(cx, this)?
            .1
            .rule
            .borrow()
            .selector_text
            .clone()
            .unwrap_or_default())
    }

    fn set_selector_text(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        let (id, entry) = rule_entry(cx, this)?;
        let base = sheet(cx, id, |s| s.base_url.clone())?;
        if let Ok(parsed) = cssom::parse_rule(&format!("{value} {{}}"), base.as_ref())
            && parsed.kind == STYLE_RULE
        {
            let mut target = entry.rule.borrow_mut();
            target.selector_text = parsed.selector_text;
            target.header = parsed.header;
            changed(cx.page);
        }
        Ok(())
    }
}

impl web::StyleSheetListImpl for Web {
    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<ObjectId>> {
        let root = cx.page.with::<SheetListObject, _>(this, |l| l.root)?;
        let owner = {
            let dom = cx.dom();
            sheet_owners(cx.page, &dom, root)
                .get(index as usize)
                .copied()
        };
        Ok(owner.and_then(|el| sheet_of_element(cx, el)))
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        let root = cx.page.with::<SheetListObject, _>(this, |l| l.root)?;
        let dom = cx.dom();
        Ok(sheet_owners(cx.page, &dom, root).len() as u32)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<ObjectId>> {
        Self::item(cx, this, index)
    }
}

pub fn rule_media(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
    let (sheet, entry) = rule_entry(cx, this)?;
    if entry.rule.borrow().kind != 4 {
        return Err(Exception::type_error("Expected a media rule"));
    }
    Ok(cx.page.alloc(MediaListObject {
        sheet,
        group: Some(entry),
    }))
}

fn media_source(cx: &Cx<'_>, id: ObjectId) -> Fallible<(ObjectId, Option<Rc<RuleEntry>>)> {
    cx.page
        .with::<MediaListObject, _>(id, |m| (m.sheet, m.group.clone()))
}

fn media_list(cx: &Cx<'_>, id: ObjectId) -> Fallible<Vec<String>> {
    let (owner, group) = media_source(cx, id)?;
    if let Some(entry) = group {
        let data = entry.rule.borrow();
        if let Some(import) = &data.import {
            return Ok(parse_media(&import.media));
        }
        let text = data
            .header
            .as_deref()
            .and_then(|h| h.strip_prefix("@media"))
            .unwrap_or_default();
        return Ok(parse_media(text));
    }
    sheet(cx, owner, |s| s.media.clone())
}

fn write_media(cx: &Cx<'_>, id: ObjectId, list: Vec<String>) -> Fallible<()> {
    let (owner, group) = media_source(cx, id)?;
    if let Some(entry) = group {
        entry.rule.borrow_mut().header =
            Some(format!("@media {}", list.join(", ")).trim_end().to_owned());
    } else {
        sheet(cx, owner, |s| s.media = list)?;
    }
    changed(cx.page);
    Ok(())
}

impl web::MediaListImpl for Web {
    fn media_text(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        Ok(media_list(cx, this)?.join(", "))
    }

    fn set_media_text(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        write_media(cx, this, parse_media(&value))
    }

    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        Ok(media_list(cx, this)?.len() as u32)
    }

    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<String>> {
        Ok(media_list(cx, this)?.get(index as usize).cloned())
    }

    fn append_medium(cx: &mut Cx<'_>, this: ObjectId, medium: String) -> Fallible<()> {
        let parsed = parse_media(&medium);
        if parsed.len() != 1 {
            return Ok(());
        }
        let mut list = media_list(cx, this)?;
        if list.contains(&parsed[0]) {
            return Ok(());
        }
        list.extend(parsed);
        write_media(cx, this, list)
    }

    fn delete_medium(cx: &mut Cx<'_>, this: ObjectId, medium: String) -> Fallible<()> {
        let parsed = parse_media(&medium);
        if parsed.len() != 1 {
            return Ok(());
        }
        let mut list = media_list(cx, this)?;
        let len = list.len();
        list.retain(|s| s != &parsed[0]);
        if list.len() == len {
            return Err(Exception::not_found("No such medium"));
        }
        write_media(cx, this, list)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<String>> {
        Self::item(cx, this, index)
    }
}

impl web::LinkStyleImpl for Web {
    fn sheet(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<ObjectId>> {
        Ok(sheet_of_element(cx, this))
    }
}

/// `styleSheets` and `adoptedStyleSheets`, for documents and shadow roots.
pub(crate) fn style_sheets(cx: &mut Cx<'_>, root: NodeId) -> ObjectId {
    cx.page.alloc(SheetListObject { root })
}

pub(crate) fn adopted_style_sheets(cx: &Cx<'_>, root: NodeId) -> Vec<ObjectId> {
    cx.page
        .styles
        .adopted
        .borrow()
        .get(&root)
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn set_adopted_style_sheets(
    cx: &mut Cx<'_>,
    root: NodeId,
    sheets: Vec<ObjectId>,
) -> Fallible<()> {
    for &id in &sheets {
        if !sheet(cx, id, |s| s.constructed())? {
            return Err(Exception::not_allowed(
                "Can't adopt non-constructed stylesheets.",
            ));
        }
    }
    let is_root = matches!(
        cx.dom().kind(root),
        NodeKind::Document(_) | NodeKind::DocumentFragment(_)
    );
    if !is_root {
        return Ok(());
    }
    let old = cx
        .page
        .styles
        .adopted
        .borrow_mut()
        .insert(root, sheets.clone())
        .unwrap_or_default();
    for id in &sheets {
        cx.pin(*id);
    }
    for id in old {
        cx.unpin(id);
    }
    changed(cx.page);
    Ok(())
}

/// The document's adopted sheets as the style engine should see them:
/// a key, the media list and the text of each enabled one.
pub(crate) fn adopted_for_engine(
    page: &PageState,
    document: NodeId,
) -> Vec<(u64, Vec<String>, String)> {
    let adopted = page.styles.adopted.borrow();
    let Some(sheets) = adopted.get(&document) else {
        return Vec::new();
    };
    sheets
        .iter()
        .enumerate()
        .filter_map(|(position, &id)| {
            let (media, text) = engine_view(page, id)?;
            let mut hasher = DefaultHasher::new();
            position.hash(&mut hasher);
            id.hash(&mut hasher);
            text.hash(&mut hasher);
            Some((hasher.finish(), media, text))
        })
        .collect()
}

/// Capture only object-backed sheets here. Untouched links keep the
/// embedder's resource loading, decoding and import handling.
pub fn capture_sheet(page: &PageState, node: NodeId) -> Option<Option<(Vec<String>, String)>> {
    if stylesheets::inactive_alternate(page, &page.dom.borrow(), node) {
        return Some(None);
    }
    let id = page.styles.sheet_objects.borrow().get(&node).copied()?;
    if let Some(text) = element_sheet_text(page, &page.dom.borrow(), node) {
        sync_element_sheet(page, id, &text);
    }
    Some(engine_view(page, id))
}

pub fn capture_adopted(page: &PageState) -> Vec<(Vec<String>, String)> {
    adopted_for_engine(page, page.document())
        .into_iter()
        .map(|(_, media, text)| (media, text))
        .collect()
}

/// A frame mirror has its own document root in the parent arena. Only
/// declarations on elements in a live frame enumerate longhands.
pub fn frame_style_names(page: &PageState, element: NodeId) -> &'static [&'static str] {
    let dom = page.dom.borrow();
    if dom.contains(element)
        && page
            .frames
            .document_owner(dom.shadow_including_root(element))
            .is_some()
    {
        catpaw_style::computed::longhand_names()
    } else {
        &[]
    }
}
