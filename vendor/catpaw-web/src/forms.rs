//! Forms: owners, selectedness, submission and reset
//! (<https://html.spec.whatwg.org/multipage/forms.html>).
//!
//! Submission builds the entry list, lets `formdata` listeners add to it,
//! encodes it by the form's method and enctype and asks the embedder to
//! navigate, or returns the submitter value to the nearest dialog.

use catpaw_dom::{Dom, NodeId};
use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId};

use crate::collections::{self, ListSource};
use crate::element;
use crate::events::{self, Event, EventData};
use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, NavigationRequest, PageState};
use crate::{Web, file_api, node};

/// Return the IDL-exposed autofill value. The field name determines
/// which optional prefixes are allowed. Only a final webauthn credential
/// token may follow it. Hidden inputs wear the autofill anchor mantle.
pub(crate) fn autocomplete(value: &str, hidden: bool) -> String {
    let lower = value.to_ascii_lowercase();
    let tokens: Vec<_> = lower.split_ascii_whitespace().collect();
    let mut fields = tokens.as_slice();
    if matches!(fields, ["on" | "off"]) {
        return if hidden {
            String::new()
        } else {
            fields[0].into()
        };
    }
    if let Some((&"webauthn", rest)) = fields.split_last() {
        if rest.is_empty() {
            return "webauthn".into();
        }
        fields = rest;
    }
    let Some((&field, mut prefix)) = fields.split_last() else {
        return String::new();
    };
    match field {
        "tel" | "tel-country-code" | "tel-national" | "tel-area-code" | "tel-local"
        | "tel-local-prefix" | "tel-local-suffix" | "tel-extension" | "email" | "impp" => {
            if let [rest @ .., "home" | "work" | "mobile" | "fax" | "pager"] = prefix {
                prefix = rest;
            }
        }
        "name"
        | "honorific-prefix"
        | "given-name"
        | "additional-name"
        | "family-name"
        | "honorific-suffix"
        | "nickname"
        | "username"
        | "new-password"
        | "current-password"
        | "one-time-code"
        | "organization-title"
        | "organization"
        | "street-address"
        | "address-line1"
        | "address-line2"
        | "address-line3"
        | "address-level4"
        | "address-level3"
        | "address-level2"
        | "address-level1"
        | "country"
        | "country-name"
        | "postal-code"
        | "cc-name"
        | "cc-given-name"
        | "cc-additional-name"
        | "cc-family-name"
        | "cc-number"
        | "cc-exp"
        | "cc-exp-month"
        | "cc-exp-year"
        | "cc-csc"
        | "cc-type"
        | "transaction-currency"
        | "transaction-amount"
        | "language"
        | "bday"
        | "bday-day"
        | "bday-month"
        | "bday-year"
        | "sex"
        | "url"
        | "photo" => {}
        _ => return String::new(),
    }
    if let [rest @ .., "shipping" | "billing"] = prefix {
        prefix = rest;
    }
    if prefix.is_empty() || matches!(prefix, [section] if section.starts_with("section-")) {
        tokens.join(" ")
    } else {
        String::new()
    }
}

fn is_html(dom: &Dom, el: NodeId, local: &str) -> bool {
    dom.is_html_element(el, local)
}

/// The form a control belongs to: the one its `form` attribute names, if
/// that is a form in the same tree, else the nearest form ancestor.
pub(crate) fn form_owner(dom: &Dom, control: NodeId) -> Option<NodeId> {
    if let Some(id) = dom.attr(control, "form")
        && dom.is_connected(control)
    {
        let root = dom.root_of(control);
        if id.is_empty() {
            return None;
        }
        return dom
            .descendants(root)
            .find(|&n| dom.attr(n, "id") == Some(id))
            .filter(|&n| is_html(dom, n, "form"));
    }
    if let Some(owner) = dom.element(control).and_then(|e| e.form_owner)
        && dom.contains(owner)
        && dom.root_of(control) == dom.root_of(owner)
    {
        return Some(owner);
    }
    dom.ancestors(control).find(|&a| is_html(dom, a, "form"))
}

/// Elements listed in `form.elements`, in tree order.
pub(crate) fn listed_controls(dom: &Dom, form: NodeId) -> Vec<NodeId> {
    let root = dom.root_of(form);
    dom.descendants(root)
        .filter(|&n| {
            let listed = dom.element(n).is_some_and(|el| {
                el.is_html()
                    && match &*el.name.local {
                        "button" | "fieldset" | "object" | "output" | "select" | "textarea" => true,
                        "input" => !el
                            .attr("type")
                            .is_some_and(|t| t.eq_ignore_ascii_case("image")),
                        _ => el.form_associated,
                    }
            });
            listed && form_owner(dom, n) == Some(form)
        })
        .collect()
}

pub fn form_indexed(cx: &Cx<'_>, form: NodeId, index: u32) -> Fallible<Option<NodeId>> {
    check_form(cx, form)?;
    Ok(listed_controls(&cx.dom(), form)
        .get(index as usize)
        .copied())
}

pub fn form_named(
    cx: &Cx<'_>,
    form: NodeId,
    name: &str,
) -> Fallible<Option<web::RadioNodeListOrElement>> {
    check_form(cx, form)?;
    if name.is_empty() {
        return Ok(None);
    }
    let dom = cx.dom();
    let matches = |n| dom.attr(n, "name") == Some(name) || dom.attr(n, "id") == Some(name);
    let mut controls: Vec<_> = listed_controls(&dom, form)
        .into_iter()
        .filter(|&n| matches(n))
        .collect();
    if controls.is_empty() {
        controls.extend(
            dom.descendants(form)
                .filter(|&n| dom.is_html_element(n, "img") && matches(n)),
        );
    }
    drop(dom);
    Ok(match controls.len() {
        0 => None,
        1 => Some(web::RadioNodeListOrElement::Element(controls[0])),
        _ => Some(web::RadioNodeListOrElement::RadioNodeList(
            collections::radio_node_list(cx.page, controls),
        )),
    })
}

pub fn form_names(cx: &Cx<'_>, form: NodeId) -> Fallible<Vec<String>> {
    check_form(cx, form)?;
    let dom = cx.dom();
    let mut names = Vec::new();
    let images = dom
        .descendants(form)
        .filter(|&n| dom.is_html_element(n, "img"));
    for el in listed_controls(&dom, form).into_iter().chain(images) {
        for key in ["id", "name"] {
            if let Some(name) = dom.attr(el, key)
                && !name.is_empty()
                && !names.iter().any(|s| s == name)
            {
                names.push(name.to_owned());
            }
        }
    }
    Ok(names)
}

/// A control that takes part in submission.
fn is_submittable(dom: &Dom, el: NodeId) -> bool {
    dom.element(el).is_some_and(|e| {
        e.is_html()
            && (e.form_associated
                || matches!(&*e.name.local, "button" | "input" | "select" | "textarea"))
    })
}

pub(crate) fn is_disabled(dom: &Dom, el: NodeId) -> bool {
    dom.attr(el, "disabled").is_some() || dom.disabled_by_fieldset(el) || dom.disabled_by_group(el)
}

impl PageState {
    /// Validate showPicker in spec order, before consuming activation.
    /// Headless controls have no platform picker UI.
    pub fn show_picker(&self, el: NodeId) -> Fallible<()> {
        let (select, exempt) = {
            let dom = self.dom.borrow();
            let select = dom.is_html_element(el, "select");
            let kind = dom
                .attr(el, "type")
                .unwrap_or_default()
                .to_ascii_lowercase();
            if is_disabled(&dom, el)
                || (!select
                    && dom.attr(el, "readonly").is_some()
                    && readonly_applies("input", &kind))
            {
                return Err(Exception::invalid_state("The control is not mutable"));
            }
            (select, !select && matches!(kind.as_str(), "file" | "color"))
        };
        if !exempt
            && let Some(top) = self.frames.top()
            && self.frames.id() != Some(top)
            && !self
                .frames
                .tree()
                .borrow()
                .active_document(top)
                .is_some_and(|root| {
                    !self.config.sandbox_origin
                        && self.storage_origin().is_some()
                        && self.storage_origin() == root.storage_origin()
                })
        {
            return Err(Exception::dom(
                "SecurityError",
                "Cross-origin picker request",
            ));
        }
        if !self.has_transient_activation() {
            return Err(Exception::dom(
                "NotAllowedError",
                "A user gesture is required",
            ));
        }
        if select && !crate::layout::with_layout(self, |tree, _| tree.box_of(el).is_some()) {
            return Err(Exception::dom(
                "NotSupportedError",
                "The select is not rendered",
            ));
        }
        self.consume_user_activation();
        Ok(())
    }
}

// ---------------------------------------------------------------- options

/// The options of a select, in tree order (those in `optgroup`s too).
pub(crate) fn options_of(dom: &Dom, select: NodeId) -> Vec<NodeId> {
    dom.descendants(select)
        .filter(|&n| is_html(dom, n, "option") && dom.option_owner(n) == Some(select))
        .collect()
}

/// An option's selectedness: what script set, else its attribute.
pub(crate) fn is_selected(cx: &Cx<'_>, option: NodeId) -> bool {
    option_selected(cx.page, option)
}

pub(crate) fn option_selected(page: &PageState, option: NodeId) -> bool {
    let dirty = page
        .form_state
        .borrow()
        .get(&option)
        .and_then(|s| s.selected.or(s.initial_selection));
    dirty.unwrap_or_else(|| page.dom.borrow().attr(option, "selected").is_some())
}

pub fn initialize_option(page: &PageState, option: NodeId, selected: bool) {
    page.form_state
        .borrow_mut()
        .entry(option)
        .or_default()
        .initial_selection = Some(selected);
}

pub(crate) fn select_became_single(page: &PageState, select: NodeId) {
    let options = options_of(&page.dom.borrow(), select);
    let mut kept = false;
    for option in options {
        if option_selected(page, option) {
            if kept {
                page.form_state
                    .borrow_mut()
                    .entry(option)
                    .or_default()
                    .selected = Some(false);
            }
            kept = true;
        }
    }
}

fn set_selectedness(cx: &Cx<'_>, option: NodeId, value: bool) {
    cx.page
        .form_state
        .borrow_mut()
        .entry(option)
        .or_default()
        .selected = Some(value);
    // Script decided: the select shows what it was told, even nothing.
    let select = {
        let dom = cx.dom();
        dom.option_owner(option)
    };
    if let Some(select) = select {
        cx.page
            .form_state
            .borrow_mut()
            .entry(select)
            .or_default()
            .no_fallback = true;
    }
}

/// The selectedness setting algorithm runs again for `select`: with
/// nothing selected, a single select shows its first option.
pub(crate) fn selectedness_reset(page: &PageState, select: NodeId) {
    if let Some(state) = page.form_state.borrow_mut().get_mut(&select) {
        state.no_fallback = false;
    }
}

/// Nodes were inserted or are being removed: the selects they sit in run
/// the selectedness setting algorithm again.
pub(crate) fn options_changed(page: &PageState, nodes: &[NodeId]) {
    let selects: Vec<NodeId> = {
        let dom = page.dom.borrow();
        nodes
            .iter()
            .filter_map(|&n| dom.ancestors(n).find(|&a| is_html(&dom, a, "select")))
            .collect()
    };
    for select in selects {
        selectedness_reset(page, select);
    }
}

/// Selects an option; in a single-select, the others become unselected.
pub(crate) fn select_option(cx: &Cx<'_>, option: NodeId, selected: bool) {
    set_selectedness(cx, option, selected);
    if !selected {
        if let Some(owner) = cx.dom().option_owner(option) {
            selectedness_reset(cx.page, owner);
        }
        return;
    }
    let others: Vec<NodeId> = {
        let dom = cx.dom();
        let Some(select) = dom.option_owner(option) else {
            return;
        };
        if dom.attr(select, "multiple").is_some() {
            return;
        }
        options_of(&dom, select)
            .into_iter()
            .filter(|&o| o != option)
            .collect()
    };
    for other in others {
        set_selectedness(cx, other, false);
    }
}

/// The options shown as selected: the selected ones, or for a single-select
/// with none, the first enabled one.
pub(crate) fn selected_options(cx: &Cx<'_>, select: NodeId) -> Vec<NodeId> {
    displayed_options(cx.page, select)
}

pub(crate) fn displayed_options(page: &PageState, select: NodeId) -> Vec<NodeId> {
    let (options, multiple, single_row) = {
        let dom = page.dom.borrow();
        (
            options_of(&dom, select),
            dom.attr(select, "multiple").is_some(),
            dom.attr(select, "size")
                .and_then(catpaw_dom::parse_integer)
                .is_none_or(|n| n <= 1),
        )
    };
    let mut selected: Vec<NodeId> = options
        .iter()
        .copied()
        .filter(|&o| option_selected(page, o))
        .collect();
    let no_fallback = page
        .form_state
        .borrow()
        .get(&select)
        .is_some_and(|s| s.no_fallback);
    if selected.is_empty() && !multiple && single_row && !no_fallback {
        let dom = page.dom.borrow();
        if let Some(first) = options.iter().copied().find(|&o| !is_disabled(&dom, o)) {
            selected.push(first);
        }
    }
    if !multiple && selected.len() > 1 {
        selected.drain(..selected.len() - 1);
    }
    selected
}

fn update_target(cx: &mut Cx<'_>, select: NodeId, target: NodeId, rebuild: bool) {
    let multiple = cx.dom().attr(select, "multiple").is_some();
    let selected = displayed_options(cx.page, select);
    if multiple && !rebuild {
        let copies = cx.dom().child_elements(target).collect::<Vec<_>>();
        for item in copies {
            let source = cx
                .page
                .form_state
                .borrow()
                .get(&item)
                .and_then(|s| s.source_option);
            if let Some(source) = source {
                let active = selected.contains(&source);
                cx.page
                    .form_state
                    .borrow_mut()
                    .entry(item)
                    .or_default()
                    .initial_selection = Some(active);
                if let Some(e) = cx.dom_mut().element_mut(item) {
                    e.checked = Some(active);
                }
            }
        }
        return;
    }
    let options = if multiple {
        options_of(&cx.dom(), select)
    } else {
        selected.clone()
    };
    let fragment = cx
        .dom_mut()
        .create_fragment(catpaw_dom::FragmentKind::Plain);
    for option in options {
        let dest = if multiple {
            let Ok(copy) = node::clone_node(cx, option, false) else {
                continue;
            };
            {
                let mut state = cx.page.form_state.borrow_mut();
                let entry = state.entry(copy).or_default();
                entry.source_option = Some(option);
                entry.selected = None;
                entry.initial_selection = Some(selected.contains(&option));
            }
            let mut d = cx.dom_mut();
            if let Some(e) = d.element_mut(copy) {
                e.checked = Some(selected.contains(&option));
            }
            d.append_child(fragment, copy);
            copy
        } else {
            fragment
        };
        let children = cx.dom().children(option).collect::<Vec<_>>();
        for child in children {
            if cx.dom().excluded_from_selectedcontent(child) {
                continue;
            }
            let copy = cx.dom_mut().clone_for_selectedcontent(child);
            crate::custom_elements::selectedcontent_associations(cx.page, child, copy);
            crate::custom_elements::subtree_created(cx.page, copy);
            let mut d = cx.dom_mut();
            d.append_child(dest, copy);
        }
    }
    node::replace_all(cx, Some(fragment), target);
}

pub(crate) fn update_content(cx: &mut Cx<'_>, select: NodeId, rebuild: bool) {
    let targets = {
        let d = cx.dom();
        if !d.contains(select) {
            return;
        }
        d.descendants(select)
            .filter(|&n| {
                d.is_html_element(n, "selectedcontent")
                    && d.selectedcontent_owner(n) == Some(select)
            })
            .collect::<Vec<_>>()
    };
    if let Some(s) = cx.page.form_state.borrow_mut().get_mut(&select) {
        s.selectedcontent_pending = false;
    }
    for target in targets {
        update_target(cx, select, target, rebuild);
    }
    crate::validation::refresh(cx, select);
}

/// Insertion uses tree-ordered post-connection steps. Moves and removals
/// queue a single update so listeners observe the old contents until the
/// microtask checkpoint.
pub(crate) fn connected_options(cx: &mut Cx<'_>, nodes: &[NodeId], defer: bool) {
    if nodes.is_empty() {
        return;
    }
    // Batch sibling options before rebuilding their shared display. A
    // fragment can insert thousands of them in a single operation.
    let mut targets = Vec::new();
    let mut choices = std::collections::HashMap::new();
    {
        let d = cx.dom();
        for &node in nodes {
            if !d.contains(node) || !d.is_connected(node) {
                continue;
            }
            let is_option = is_html(&d, node, "option");
            let owner = if is_html(&d, node, "selectedcontent") {
                d.selectedcontent_owner(node)
            } else if is_option {
                d.option_owner(node)
            } else {
                None
            };
            let Some(select) = owner else { continue };
            let choice = choices.entry(select).or_insert_with(|| {
                targets.push(select);
                None
            });
            if is_option && option_selected(cx.page, node) && d.attr(select, "multiple").is_none() {
                *choice = Some(node);
            }
        }
    }
    for select in targets {
        if let Some(node) = choices[&select] {
            let options = options_of(&cx.dom(), select);
            for other in options {
                if other != node && option_selected(cx.page, other) {
                    let mut states = cx.page.form_state.borrow_mut();
                    let state = states.entry(other).or_default();
                    if state.selected.is_some() {
                        state.selected = Some(false)
                    } else {
                        state.initial_selection = Some(false)
                    }
                }
            }
        }
        if defer {
            schedule_content(cx.page, select)
        } else {
            update_content(cx, select, true)
        }
    }
}

fn schedule_content(page: &PageState, select: NodeId) {
    let d = page.dom.borrow();
    if !d.descendants(select).any(|n| {
        d.is_html_element(n, "selectedcontent") && d.selectedcontent_owner(n) == Some(select)
    }) {
        return;
    }
    drop(d);
    {
        let mut states = page.form_state.borrow_mut();
        let state = states.entry(select).or_default();
        if state.selectedcontent_pending {
            return;
        }
        state.selectedcontent_pending = true;
    }
    page.queue_microtask(move |cx| {
        let pending = cx
            .page
            .form_state
            .borrow()
            .get(&select)
            .is_some_and(|s| s.selectedcontent_pending);
        if pending {
            update_content(cx, select, true);
        }
    });
}

pub(crate) fn leaving_options(cx: &Cx<'_>, root: NodeId) {
    let options = {
        let d = cx.dom();
        if !d.is_element(root) {
            return;
        }
        let Some(select) = d.ancestors(root).find(|&a| is_html(&d, a, "select")) else {
            return;
        };
        let opts = d
            .traverse(root)
            .filter(|&n| is_html(&d, n, "option") && d.option_owner(n) == Some(select))
            .collect::<Vec<_>>();
        if opts.is_empty() {
            return;
        }
        (select, opts)
    };
    let (select, items) = options;
    let selected = displayed_options(cx.page, select);
    for id in items {
        if selected.contains(&id) && !option_selected(cx.page, id) {
            cx.page
                .form_state
                .borrow_mut()
                .entry(id)
                .or_default()
                .initial_selection = Some(true);
        }
    }
    schedule_content(cx.page, select);
}

/// An option's value: its attribute, or its text.
pub(crate) fn option_value(dom: &Dom, option: NodeId) -> String {
    match dom.attr(option, "value") {
        Some(v) => v.to_string(),
        None => option_text(dom, option),
    }
}

pub(crate) fn option_text(dom: &Dom, option: NodeId) -> String {
    let mut text = String::new();
    let mut stack: Vec<_> = dom.children(option).collect();
    stack.reverse();
    while let Some(n) = stack.pop() {
        if let Some(s) = dom.node(n).as_text() {
            text.push_str(s);
        } else if let Some(el) = dom.element(n) {
            if (el.is_html() && matches!(&*el.name.local, "script" | "img"))
                || (el.name.ns == catpaw_dom::ns!(svg) && &*el.name.local == "script")
            {
                continue;
            }
            let start = stack.len();
            stack.extend(dom.children(n));
            stack[start..].reverse();
        }
    }
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------- validation

/// Check the same constraints as each control's live validity state.
/// An invalid event fires on each failing candidate.
fn validate(cx: &mut Cx<'_>, form: NodeId) -> bool {
    let controls: Vec<NodeId> = {
        let dom = cx.dom();
        listed_controls(&dom, form)
            .into_iter()
            .filter(|&c| is_submittable(&dom, c) && !is_disabled(&dom, c))
            .collect()
    };
    let mut valid = true;
    for control in controls {
        if control_is_valid(cx, control) {
            continue;
        }
        valid = false;
        events::fire(cx, EventTargetRef::Node(control), "invalid", false, true);
    }
    valid
}

/// Whether the `readonly` attribute applies to a control: a textarea, or
/// an input of a type that takes text (an unknown type is text).
pub(crate) fn readonly_applies(local: &str, type_: &str) -> bool {
    match local {
        "textarea" => true,
        "input" => !matches!(
            type_,
            "hidden"
                | "range"
                | "color"
                | "checkbox"
                | "radio"
                | "file"
                | "submit"
                | "image"
                | "reset"
                | "button"
        ),
        _ => false,
    }
}

fn control_is_valid(cx: &mut Cx<'_>, control: NodeId) -> bool {
    crate::validation::state(cx, control).is_ok_and(|state| state.valid_for_submission())
}

// ------------------------------------------------------------- submission

/// How a form asks to be submitted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Submission {
    /// `form.submit()`: no validation, no `submit` event.
    FromSubmitMethod,
    /// A button, `requestSubmit()` or implicit submission.
    Normal,
}

fn submitter_attr(
    cx: &Cx<'_>,
    form: NodeId,
    submitter: Option<NodeId>,
    name: &str,
) -> Option<String> {
    let dom = cx.dom();
    submitter
        .and_then(|s| dom.attr(s, &format!("form{name}")).map(str::to_string))
        .or_else(|| dom.attr(form, name).map(str::to_string))
}

pub(crate) fn check_submitter(dom: &Dom, this: NodeId, button: NodeId) -> Fallible<()> {
    let is_submit_button = dom.element(button).is_some_and(|el| {
        el.is_html()
            && match &*el.name.local {
                "button" => el
                    .attr("type")
                    .is_none_or(|t| t.eq_ignore_ascii_case("submit")),
                "input" => el.attr("type").is_some_and(|t| {
                    t.eq_ignore_ascii_case("submit") || t.eq_ignore_ascii_case("image")
                }),
                _ => false,
            }
    });
    if !is_submit_button {
        return Err(Exception::type_error(
            "The submitter is not a submit button",
        ));
    }
    if form_owner(dom, button) != Some(this) {
        return Err(Exception::not_found(
            "The submitter is not owned by this form",
        ));
    }
    Ok(())
}

/// Dispatch the formdata event while the entry list is marked as being
/// constructed, so listeners can edit it but cannot recursively rebuild it.
pub(crate) fn construct_data(
    cx: &mut Cx<'_>,
    form: NodeId,
    submitter: Option<NodeId>,
    encoding: &'static encoding_rs::Encoding,
) -> Fallible<ObjectId> {
    if !cx
        .page
        .singletons
        .borrow_mut()
        .building_form_data
        .insert(form)
    {
        return Err(Exception::invalid_state(
            "Form data is already being constructed",
        ));
    }
    let result = file_api::entry_list(cx, form, submitter, encoding).map(|entries| {
        let form_data = file_api::form_data_object(cx.page, entries);
        cx.pin(form_data);
        // A listener may keep the event after the submitter releases the
        // entry list. Event::held releases this second pin on collection.
        cx.pin(form_data);
        let mut event = Event::new("formdata", true, false, cx.page.clock.peek());
        event.iface = InterfaceId::FormDataEvent;
        event.trusted = true;
        event.data = EventData::FormData { form_data };
        let event = cx.page.alloc(event);
        events::dispatch(cx, EventTargetRef::Node(form), event);
        form_data
    });
    cx.page
        .singletons
        .borrow_mut()
        .building_form_data
        .remove(&form);
    result
}

/// A navigation chosen after a submit event supersedes older pending
/// submissions to its own target. A script URL need not navigate at all.
pub(crate) fn supersede(page: &crate::PageState, target: crate::frames::FrameId, url: &url::Url) {
    // A same-document scroll does not compete for a document load.
    // An initially blank frame may still resolve the link against its owner.
    if url.fragment().is_some() {
        let base = |value: &url::Url| {
            let mut u = value.clone();
            u.set_fragment(None);
            u
        };
        let tree = page.frames.tree();
        let active = tree.borrow().active_document(target);
        let dest = base(url);
        if active
            .as_ref()
            .is_some_and(|p| base(&p.url.borrow()) == dest)
            || (active.is_none_or(|p| crate::frames::is_initial_blank(&p.url.borrow()))
                && base(&page.url.borrow()) == dest)
        {
            return;
        }
    }
    page.singletons
        .borrow_mut()
        .planned_submissions
        .retain(|(_, destination), _| *destination != Some(target));
}

/// <https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm>
pub(crate) fn submit(cx: &mut Cx<'_>, form: NodeId, submitter: Option<NodeId>, how: Submission) {
    {
        let dom = cx.dom();
        if !dom.contains(form) || !dom.is_connected(form) {
            return;
        }
    }
    if cx
        .page
        .singletons
        .borrow()
        .building_form_data
        .contains(&form)
    {
        return;
    }
    if how == Submission::Normal {
        if !cx
            .page
            .singletons
            .borrow_mut()
            .firing_submission
            .insert(form)
        {
            return;
        }
        let no_validate = {
            let dom = cx.dom();
            dom.attr(form, "novalidate").is_some()
                || submitter.is_some_and(|s| dom.attr(s, "formnovalidate").is_some())
        };
        if !no_validate && !validate(cx, form) {
            cx.page
                .singletons
                .borrow_mut()
                .firing_submission
                .remove(&form);
            return;
        }
        let mut event = Event::new("submit", true, true, cx.page.clock.peek());
        event.iface = InterfaceId::SubmitEvent;
        event.trusted = true;
        event.data = EventData::Submit { submitter };
        let event = cx.page.alloc(event);
        let proceed = events::dispatch(cx, EventTargetRef::Node(form), event);
        cx.page
            .singletons
            .borrow_mut()
            .firing_submission
            .remove(&form);
        if !proceed {
            return;
        }
        // A listener may have taken the form out of the document.
        let dom = cx.dom();
        if !dom.contains(form) || !dom.is_connected(form) {
            return;
        }
    }

    // Use the first supported label. Choose once, before firing formdata, using
    // HTML's pick-an-encoding algorithm, including numeric references.
    let encoding = cx
        .dom()
        .attr(form, "accept-charset")
        .and_then(|labels| {
            labels
                .split_ascii_whitespace()
                .find_map(|s| encoding_rs::Encoding::for_label(s.as_bytes()))
        })
        .unwrap_or_else(|| crate::hyperlink::document_encoding(cx))
        .output_encoding();
    let Ok(form_data) = construct_data(cx, form, submitter, encoding) else {
        return;
    };

    if !cx.dom().contains(form) || !cx.dom().is_connected(form) {
        cx.unpin(form_data);
        return;
    }
    let method = submitter_attr(cx, form, submitter, "method")
        .map(|m| m.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let method = match method.as_str() {
        "post" => "POST",
        "dialog" => {
            cx.unpin(form_data);
            let dialog = cx
                .dom()
                .ancestors(form)
                .find(|&el| cx.dom().is_html_element(el, "dialog"));
            if let Some(dialog) = dialog {
                let value =
                    submitter.map(|el| cx.dom().attr(el, "value").unwrap_or_default().to_string());
                crate::overlays::close(cx, dialog, value, false, None);
            }
            return;
        }
        _ => "GET",
    };
    let enctype = submitter_attr(cx, form, submitter, "enctype")
        .map(|e| e.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let action = submitter_attr(cx, form, submitter, "action")
        .filter(|a| !a.trim().is_empty())
        .and_then(|a| {
            // Query bytes in the action URL always use the document's
            // encoding. The entry list can have a different accept-charset.
            let base = node::base_url(cx, form).unwrap_or_else(|| cx.page.base_url());
            crate::hyperlink::resolve(&base, a.trim(), crate::hyperlink::document_encoding(cx))
        })
        .unwrap_or_else(|| cx.page.url.borrow().clone());

    let target = submitter_attr(cx, form, submitter, "target").unwrap_or_default();
    let request = match (action.scheme(), method) {
        ("javascript", _) => Some(NavigationRequest::get(action.clone(), true)),
        (_, "GET") => {
            let query = file_api::urlencoded_body(cx, form_data, encoding).unwrap_or_default();
            let mut url = action.clone();
            url.set_query(Some(&query));
            Some(NavigationRequest::get(url, false))
        }
        (_, _) => {
            let body = match enctype.as_str() {
                "multipart/form-data" => {
                    file_api::multipart_with_encoding(cx, form_data, encoding).ok()
                }
                "text/plain" => file_api::text_plain_body(cx, form_data, encoding)
                    .ok()
                    .map(|b| (b, "text/plain".to_string())),
                _ => file_api::urlencoded_body(cx, form_data, encoding)
                    .ok()
                    .map(|b| {
                        (
                            b.into_bytes(),
                            "application/x-www-form-urlencoded".to_string(),
                        )
                    }),
            };
            body.map(|(bytes, content_type)| NavigationRequest {
                method: "POST".to_string(),
                body: Some((content_type, bytes)),
                ..NavigationRequest::get(action.clone(), false)
            })
        }
    };
    cx.unpin(form_data);
    let Some(mut request) = request else { return };
    let rel = cx.dom().attr(form, "rel").unwrap_or_default().to_owned();
    let has = |key: &str| {
        rel.split_ascii_whitespace()
            .any(|item| item.eq_ignore_ascii_case(key))
    };
    let features = if has("noreferrer") {
        "noreferrer"
    } else if has("noopener") || (target.eq_ignore_ascii_case("_blank") && !has("opener")) {
        "noopener"
    } else {
        ""
    };
    let this = cx.page.frames.id();
    let destination = if target.is_empty() {
        this
    } else {
        crate::frames::resolve_target(cx, &target, !features.is_empty())
    };
    if destination == this
        && cx.page.frames.parent().is_some()
        && !cx.page.frames.completely_loaded()
        && !cx.page.has_transient_activation()
    {
        request.replace = true;
    }
    // Capture the URL, body and target while the submitter still has its
    // submitted value. A default action supersedes an earlier plan from
    // the same form's click handler. Independent explicit targets can run.
    let key = (form, destination);
    let generation = {
        let mut state = cx.page.singletons.borrow_mut();
        if how == Submission::Normal {
            state.planned_submissions.retain(|(id, _), _| *id != form);
        }
        state.submission_counter = state.submission_counter.wrapping_add(1);
        let generation = state.submission_counter;
        state.planned_submissions.insert(key, generation);
        generation
    };
    crate::event_loop::queue_task(cx.page, "form navigation", move |cx| {
        {
            let mut state = cx.page.singletons.borrow_mut();
            if state.planned_submissions.get(&key) != Some(&generation) {
                return;
            }
            state.planned_submissions.remove(&key);
        }
        if destination == this {
            if request.url.scheme() == "javascript" {
                crate::script_url::queue(cx.page, &request.url);
            } else {
                *cx.page.navigation.borrow_mut() = Some(request);
            }
        } else if let Some(frame) = destination {
            cx.page.frames.navigate(frame, request);
        } else if request.method == "GET" {
            crate::frames::open_popup(cx, Some(request.url), &target, features);
        }
    });
}

/// <https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#resetting-a-form>
pub(crate) fn reset(cx: &mut Cx<'_>, form: NodeId) {
    if !events::fire(cx, EventTargetRef::Node(form), "reset", true, true) {
        return;
    }
    let controls: Vec<NodeId> = {
        let dom = cx.dom();
        let mut controls = listed_controls(&dom, form);
        for select in controls.clone() {
            if is_html(&dom, select, "select") {
                controls.extend(options_of(&dom, select));
            }
        }
        controls
    };
    {
        let mut state = cx.page.form_state.borrow_mut();
        for control in &controls {
            if let Some(e) = cx.dom_mut().element_mut(*control) {
                e.checked = None;
                e.value_empty = None;
                e.value_rtl = None;
            }
            if let Some(entry) = state.get_mut(control) {
                let message = std::mem::take(&mut entry.custom_validation);
                *entry = Default::default();
                entry.custom_validation = message;
            }
        }
    }
    for &el in &controls {
        if cx.dom().element(el).is_some_and(|e| e.form_associated) {
            crate::custom_elements::reset_control(cx.page, el);
        }
    }
    // File inputs go back to choosing nothing.
    let files: Vec<NodeId> = {
        let dom = cx.dom();
        controls
            .into_iter()
            .filter(|&c| {
                is_html(&dom, c, "input")
                    && dom
                        .attr(c, "type")
                        .is_some_and(|t| t.trim().eq_ignore_ascii_case("file"))
            })
            .collect()
    };
    for input in files {
        crate::file_api::set_file_list(cx, input, None);
    }
}

/// The button that a form submits with when Enter is pressed in a field:
/// its first submit button in tree order.
pub(crate) fn default_button(dom: &Dom, form: NodeId) -> Option<NodeId> {
    listed_controls(dom, form).into_iter().find(|&c| {
        dom.element(c).is_some_and(|el| {
            let type_ = el.attr("type").map(|t| t.trim().to_ascii_lowercase());
            match &*el.name.local {
                "button" => matches!(type_.as_deref(), None | Some("submit")),
                "input" => matches!(type_.as_deref(), Some("submit") | Some("image")),
                _ => false,
            }
        })
    })
}

/// <https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#implicit-submission>
pub(crate) fn implicit_submission(cx: &mut Cx<'_>, control: NodeId) {
    let (form, button, field_count) = {
        let dom = cx.dom();
        let Some(form) = form_owner(&dom, control) else {
            return;
        };
        let button = default_button(&dom, form);
        let fields = listed_controls(&dom, form)
            .into_iter()
            .filter(|&c| {
                is_html(&dom, c, "input")
                    && matches!(
                        dom.attr(c, "type")
                            .map(|t| t.trim().to_ascii_lowercase())
                            .as_deref(),
                        None | Some(
                            "text"
                                | "search"
                                | "url"
                                | "tel"
                                | "email"
                                | "password"
                                | "date"
                                | "month"
                                | "week"
                                | "time"
                                | "datetime-local"
                                | "number"
                        )
                    )
            })
            .count();
        (form, button, fields)
    };
    match button {
        Some(button) => {
            if !is_disabled(&cx.dom(), button) {
                crate::activation::click(cx, button, true);
            }
        }
        None if field_count == 1 => submit(cx, form, None, Submission::Normal),
        None => {}
    }
}

// ---------------------------------------------------------------- bindings

fn check_form(cx: &Cx<'_>, form: NodeId) -> Fallible<()> {
    node::check(cx, form)?;
    if !is_html(&cx.dom(), form, "form") {
        return Err(Exception::type_error("not a form element"));
    }
    Ok(())
}

impl web::HTMLFormElementImpl for Web {
    fn submit(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        check_form(cx, this)?;
        submit(cx, this, None, Submission::FromSubmitMethod);
        Ok(())
    }

    fn request_submit(cx: &mut Cx<'_>, this: NodeId, submitter: Option<NodeId>) -> Fallible<()> {
        check_form(cx, this)?;
        if let Some(button) = submitter {
            let dom = cx.dom();
            check_submitter(&dom, this, button)?;
        }
        submit(cx, this, submitter, Submission::Normal);
        Ok(())
    }

    fn reset(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        check_form(cx, this)?;
        reset(cx, this);
        Ok(())
    }

    fn elements(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        check_form(cx, this)?;
        Ok(collections::html_collection_as(
            cx.page,
            ListSource::FormControls(this),
            InterfaceId::HTMLFormControlsCollection,
        ))
    }

    fn length(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        check_form(cx, this)?;
        Ok(listed_controls(&cx.dom(), this).len() as u32)
    }

    fn check_validity(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        check_form(cx, this)?;
        Ok(validate(cx, this))
    }

    fn action(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        let attr = cx.dom().attr(this, "action").map(str::to_string);
        Ok(match attr {
            Some(a) if !a.trim().is_empty() => node::base_url(cx, this)
                .unwrap_or_else(|| cx.page.base_url())
                .join(a.trim())
                .map(|u| u.to_string())
                .unwrap_or(a),
            _ => cx.page.url.borrow().to_string(),
        })
    }

    fn set_action(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        element::set_attr(cx, this, "action", value)
    }

    fn method(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        let value = cx
            .dom()
            .attr(this, "method")
            .map(|m| m.trim().to_ascii_lowercase());
        Ok(match value.as_deref() {
            Some("post") => "post",
            Some("dialog") => "dialog",
            _ => "get",
        }
        .to_string())
    }

    fn set_method(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        element::set_attr(cx, this, "method", value)
    }

    fn enctype(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        let value = cx
            .dom()
            .attr(this, "enctype")
            .map(|m| m.trim().to_ascii_lowercase());
        Ok(match value.as_deref() {
            Some("multipart/form-data") => "multipart/form-data",
            Some("text/plain") => "text/plain",
            _ => "application/x-www-form-urlencoded",
        }
        .to_string())
    }

    fn set_enctype(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        element::set_attr(cx, this, "enctype", value)
    }

    fn encoding(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        <Self as web::HTMLFormElementImpl>::enctype(cx, this)
    }

    fn set_encoding(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        element::set_attr(cx, this, "enctype", value)
    }

    fn target(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(cx
            .dom()
            .attr(this, "target")
            .map(str::to_string)
            .unwrap_or_default())
    }

    fn set_target(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        element::set_attr(cx, this, "target", value)
    }

    fn report_validity(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        check_form(cx, this)?;
        Ok(validate(cx, this))
    }
}

/// Both a select and its options collection have the same indexed setter.
pub fn set_option_at(
    cx: &mut Cx<'_>,
    select: NodeId,
    index: u32,
    option: Option<NodeId>,
) -> Fallible<()> {
    node::check(cx, select)?;
    let options = options_of(&cx.dom(), select);
    let old = options.get(index as usize).copied();
    if let Some(value) = option {
        if let Some(old) = old {
            let parent = cx.dom().parent(old).unwrap_or(select);
            if value != old {
                node::replace(cx, old, value, parent)?;
            }
        } else if index < 100_000 {
            <Web as web::HTMLSelectElementImpl>::set_length(cx, select, index)?;
            node::append(cx, value, select)?;
        }
    } else if let Some(old) = old {
        node::remove(cx, old, false);
    }
    Ok(())
}

impl web::HTMLSelectElementImpl for Web {
    fn type_(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(if cx.dom().attr(this, "multiple").is_some() {
            "select-multiple".to_string()
        } else {
            "select-one".to_string()
        })
    }

    fn value(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        let selected = selected_options(cx, this);
        let dom = cx.dom();
        Ok(selected
            .first()
            .map(|&o| option_value(&dom, o))
            .unwrap_or_default())
    }

    fn set_value(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        node::check(cx, this)?;
        let options = options_of(&cx.dom(), this);
        let mut matched = false;
        for option in options {
            let is_match = !matched && option_value(&cx.dom(), option) == value;
            set_selectedness(cx, option, is_match);
            matched |= is_match;
        }
        update_content(cx, this, false);
        Ok(())
    }

    fn selected_index(cx: &mut Cx<'_>, this: NodeId) -> Fallible<i32> {
        node::check(cx, this)?;
        let selected = selected_options(cx, this);
        let options = options_of(&cx.dom(), this);
        Ok(selected
            .first()
            .and_then(|s| options.iter().position(|o| o == s))
            .map_or(-1, |i| i as i32))
    }

    fn set_selected_index(cx: &mut Cx<'_>, this: NodeId, index: i32) -> Fallible<()> {
        node::check(cx, this)?;
        let options = options_of(&cx.dom(), this);
        for (i, option) in options.into_iter().enumerate() {
            set_selectedness(cx, option, i as i32 == index);
        }
        update_content(cx, this, false);
        Ok(())
    }

    fn options(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(collections::html_collection_as(
            cx.page,
            ListSource::Options(this),
            InterfaceId::HTMLOptionsCollection,
        ))
    }

    fn length(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        node::check(cx, this)?;
        Ok(options_of(&cx.dom(), this).len() as u32)
    }

    fn set_length(cx: &mut Cx<'_>, this: NodeId, length: u32) -> Fallible<()> {
        node::check(cx, this)?;
        let options = options_of(&cx.dom(), this);
        // Bound generated nodes in sparse assignments and gigantic
        // length writes. Shrinking an existing list is always allowed.
        if length > 100_000 && length as usize > options.len() {
            return Ok(());
        }
        if (length as usize) < options.len() {
            for option in &options[length as usize..] {
                <Web as web::ChildNodeImpl>::remove(cx, *option)?;
            }
        } else if length as usize > options.len() {
            // Insert all new options in one operation. Extending the
            // list one element at a time recounts all earlier children.
            let fragment = {
                let mut dom = cx.dom_mut();
                let fragment = dom.create_fragment(catpaw_dom::FragmentKind::Plain);
                for _ in options.len()..length as usize {
                    let option = dom.create_html_element("option", Vec::new());
                    dom.append_child(fragment, option);
                }
                fragment
            };
            node::append(cx, fragment, this)?;
        }
        Ok(())
    }

    fn item(cx: &mut Cx<'_>, this: NodeId, index: u32) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        Ok(options_of(&cx.dom(), this).get(index as usize).copied())
    }

    fn selected_options(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(collections::html_collection(
            cx.page,
            ListSource::SelectedOptions(this),
        ))
    }

    /// <https://html.spec.whatwg.org/#dom-htmloptionscollection-add>
    fn add(
        cx: &mut Cx<'_>,
        this: NodeId,
        element: web::HTMLOptionElementOrHTMLOptGroupElement,
        before: Option<web::HTMLElementOrLong>,
    ) -> Fallible<()> {
        node::check(cx, this)?;
        let element = match element {
            web::HTMLOptionElementOrHTMLOptGroupElement::HTMLOptionElement(e)
            | web::HTMLOptionElementOrHTMLOptGroupElement::HTMLOptGroupElement(e) => e,
        };
        if element == this || cx.dom().ancestors(this).any(|a| a == element) {
            return Err(Exception::dom(
                "HierarchyRequestError",
                "The element to add contains the select element",
            ));
        }
        let reference = match before {
            Some(web::HTMLElementOrLong::HTMLElement(before)) => {
                if !cx.dom().ancestors(before).any(|a| a == this) {
                    return Err(Exception::dom(
                        "NotFoundError",
                        "The element to add before is not in the select element",
                    ));
                }
                if before == element {
                    return Ok(());
                }
                Some(before)
            }
            Some(web::HTMLElementOrLong::Long(index)) => usize::try_from(index)
                .ok()
                .and_then(|i| options_of(&cx.dom(), this).get(i).copied()),
            None => None,
        };
        let parent = reference.and_then(|r| cx.dom().parent(r)).unwrap_or(this);
        <Web as web::NodeImpl>::insert_before(cx, parent, element, reference)?;
        Ok(())
    }

    fn remove(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        <Web as web::ChildNodeImpl>::remove(cx, this)
    }

    fn remove_overload2(cx: &mut Cx<'_>, this: NodeId, index: i32) -> Fallible<()> {
        node::check(cx, this)?;
        let option = usize::try_from(index)
            .ok()
            .and_then(|i| options_of(&cx.dom(), this).get(i).copied());
        if let Some(option) = option {
            <Web as web::ChildNodeImpl>::remove(cx, option)?;
        }
        Ok(())
    }

    fn form(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        Ok(form_owner(&cx.dom(), this))
    }
}

impl web::HTMLOptionElementImpl for Web {
    fn selected(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        let owner = cx.dom().option_owner(this);
        Ok(owner.map_or_else(
            || is_selected(cx, this),
            |select| displayed_options(cx.page, select).contains(&this),
        ))
    }

    fn set_selected(cx: &mut Cx<'_>, this: NodeId, value: bool) -> Fallible<()> {
        node::check(cx, this)?;
        select_option(cx, this, value);
        let owner = cx.dom().option_owner(this);
        if let Some(select) = owner {
            update_content(cx, select, false);
        }
        Ok(())
    }

    fn default_selected(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(cx.dom().attr(this, "selected").is_some())
    }

    fn set_default_selected(cx: &mut Cx<'_>, this: NodeId, value: bool) -> Fallible<()> {
        node::check(cx, this)?;
        if value {
            element::set_attr(cx, this, "selected", String::new())
        } else {
            element::remove_attr(cx, this, "selected");
            Ok(())
        }
    }

    fn value(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(option_value(&cx.dom(), this))
    }

    fn set_value(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        node::check(cx, this)?;
        element::set_attr(cx, this, "value", value)
    }

    fn text(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(option_text(&cx.dom(), this))
    }

    fn set_text(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        node::check(cx, this)?;
        <Web as web::NodeImpl>::set_text_content(cx, this, Some(value))
    }

    fn index(cx: &mut Cx<'_>, this: NodeId) -> Fallible<i32> {
        node::check(cx, this)?;
        let dom = cx.dom();
        let Some(select) = dom.option_owner(this) else {
            return Ok(0);
        };
        Ok(options_of(&dom, select)
            .iter()
            .position(|&o| o == this)
            .map_or(0, |i| i as i32))
    }

    fn form(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        let dom = cx.dom();
        let select = dom.option_owner(this);
        Ok(select.and_then(|s| form_owner(&dom, s)))
    }
}

impl web::HTMLButtonElementImpl for Web {
    fn form(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        Ok(form_owner(&cx.dom(), this))
    }

    /// The auto state reflects as button for a command invoker.
    fn type_(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        let ty = cx
            .dom()
            .attr(this, "type")
            .map(|t| t.to_ascii_lowercase())
            .filter(|t| matches!(t.as_str(), "submit" | "reset" | "button"));
        Ok(ty.unwrap_or_else(|| {
            let dom = cx.dom();
            if dom.attr(this, "command").is_some() || dom.attr(this, "commandfor").is_some() {
                "button".to_owned()
            } else {
                "submit".to_owned()
            }
        }))
    }

    fn set_type(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        node::check(cx, this)?;
        crate::element::set_attr(cx, this, "type", value)
    }
}

impl web::HTMLLabelElementImpl for Web {
    fn form(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        let control = labeled_control(&cx.dom(), this);
        Ok(control.and_then(|c| form_owner(&cx.dom(), c)))
    }

    fn control(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        Ok(labeled_control(&cx.dom(), this))
    }
}

/// The control a label is for: the element its `for` names, else the first
/// labelable descendant.
pub(crate) fn labeled_control(dom: &Dom, label: NodeId) -> Option<NodeId> {
    let labelable = |n: NodeId| {
        dom.element(n).is_some_and(|el| {
            el.is_html()
                && match &*el.name.local {
                    "button" | "meter" | "output" | "progress" | "select" | "textarea" => true,
                    "input" => !el
                        .attr("type")
                        .is_some_and(|t| t.eq_ignore_ascii_case("hidden")),
                    _ => el.form_associated,
                }
        })
    };
    if let Some(id) = dom.attr(label, "for") {
        let root = dom.root_of(label);
        return dom
            .descendants(root)
            .find(|&n| dom.attr(n, "id") == Some(id))
            .filter(|&n| labelable(n));
    }
    dom.descendants(label).find(|&n| labelable(n))
}

impl web::HTMLFormControlsCollectionImpl for Web {
    fn named_item(
        cx: &mut Cx<'_>,
        this: ObjectId,
        name: String,
    ) -> Fallible<Option<web::RadioNodeListOrElement>> {
        <Self as web::HTMLFormControlsCollectionImpl>::named_get(cx, this, &name)
    }

    fn named_get(
        cx: &mut Cx<'_>,
        this: ObjectId,
        name: &str,
    ) -> Fallible<Option<web::RadioNodeListOrElement>> {
        if name.is_empty() {
            return Ok(None);
        }
        let matches: Vec<NodeId> = {
            let items = collections::items_of(cx, this)?;
            let dom = cx.dom();
            items
                .into_iter()
                .filter(|&n| dom.attr(n, "id") == Some(name) || dom.attr(n, "name") == Some(name))
                .collect()
        };
        Ok(match matches.len() {
            0 => None,
            1 => Some(web::RadioNodeListOrElement::Element(matches[0])),
            _ => Some(web::RadioNodeListOrElement::RadioNodeList(
                collections::radio_node_list(cx.page, matches),
            )),
        })
    }

    fn named_properties(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<String>> {
        let items = collections::items_of(cx, this)?;
        let dom = cx.dom();
        let mut names = Vec::new();
        for item in items {
            for attr in ["id", "name"] {
                if let Some(value) = dom.attr(item, attr)
                    && !value.is_empty()
                    && !names.iter().any(|n| n == value)
                {
                    names.push(value.to_string());
                }
            }
        }
        Ok(names)
    }
}

impl web::RadioNodeListImpl for Web {
    fn value(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        let items = collections::items_of(cx, this)?;
        for item in items {
            let is_radio = {
                let dom = cx.dom();
                is_html(&dom, item, "input")
                    && dom
                        .attr(item, "type")
                        .is_some_and(|t| t.eq_ignore_ascii_case("radio"))
            };
            if is_radio && element::is_checked(cx, item) {
                return Ok(cx
                    .dom()
                    .attr(item, "value")
                    .map_or_else(|| "on".to_string(), str::to_string));
            }
        }
        Ok(String::new())
    }

    fn set_value(cx: &mut Cx<'_>, this: ObjectId, value: String) -> Fallible<()> {
        let items = collections::items_of(cx, this)?;
        let target = {
            let dom = cx.dom();
            items.into_iter().find(|&item| {
                is_html(&dom, item, "input")
                    && dom
                        .attr(item, "type")
                        .is_some_and(|t| t.eq_ignore_ascii_case("radio"))
                    && dom.attr(item, "value").unwrap_or("on") == value
            })
        };
        if let Some(radio) = target {
            element::set_checked(cx, radio, true);
        }
        Ok(())
    }
}

impl web::SubmitEventImpl for Web {
    fn submitter(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<NodeId>> {
        cx.page.with::<Event, _>(this, |e| match &e.data {
            EventData::Submit { submitter } => *submitter,
            _ => None,
        })
    }
}

impl web::FormDataEventImpl for Web {
    fn form_data(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        let form_data = cx.page.with::<Event, _>(this, |e| match &e.data {
            EventData::FormData { form_data } => Some(*form_data),
            _ => None,
        })?;
        form_data.ok_or_else(|| Exception::invalid_state("the event has no form data"))
    }
}

#[cfg(test)]
mod autofill_tests {
    use super::autocomplete;

    #[test]
    fn validates_order_and_field_category() {
        assert_eq!(
            autocomplete(" Section-X	Billing  HOME TEL WEBauthn", false),
            "section-x billing home tel webauthn"
        );
        assert_eq!(autocomplete("on", true), "");
        assert_eq!(autocomplete("OFF", false), "off");
        assert_eq!(autocomplete("shipping home name", false), "");
        assert_eq!(autocomplete("work billing email", false), "");
        assert_eq!(autocomplete("off webauthn", false), "");
    }
}
