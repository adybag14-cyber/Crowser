//! Custom elements (<https://html.spec.whatwg.org/multipage/custom-elements.html>):
//! the registry, upgrades, and the reactions that run lifecycle callbacks.
//!
//! Elements the parser makes are upgraded once a definition exists for
//! them, as are elements made from markup; `createElement()` and `new`
//! construct synchronously. Customized built-in elements (`is`) are
//! supported in the same way. Form controls can opt in at definition time.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};

use catpaw_dom::{Attr, CustomElementState, Dom, LocalName, NodeId, QualName, ns};
use catpaw_js::{Callback, Exception, Fallible, ObjectId, PromiseRef, Value};

use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, node, platform_object};

/// One `customElements.define()`.
pub struct Definition {
    scope: Scope,
    name: String,
    local_name: String,
    pub(crate) constructor: Callback,
    observed_attributes: Vec<String>,
    disable_shadow: bool,
    disable_internals: bool,
    form_associated: bool,
    form_callback: Option<Callback>,
    disabled_callback: Option<Callback>,
    reset_callback: Option<Callback>,
    connected: Option<Callback>,
    disconnected: Option<Callback>,
    connected_move: Option<Callback>,
    adopted: Option<Callback>,
    attribute_changed: Option<Callback>,
    /// The elements being upgraded through this definition's constructor,
    /// innermost last; `None` once the constructor has claimed one.
    construction_stack: Vec<Option<NodeId>>,
}

impl Definition {
    pub fn is_autonomous(&self) -> bool {
        self.local_name == self.name
    }

    pub fn local_name(&self) -> &str {
        &self.local_name
    }
}

enum Reaction {
    Upgrade(u32),
    Callback {
        callback: Callback,
        args: Vec<Value>,
    },
}

/// The page's `CustomElementRegistry`.
#[derive(Default)]
pub(crate) struct Registry {
    definitions: RefCell<Vec<Definition>>,
    has_definitions: Cell<bool>,
    has_associations: Cell<bool>,
    /// Promises from `whenDefined()` for names not defined yet.
    when_defined: RefCell<HashMap<(Scope, String), Vec<PromiseRef>>>,
    /// A definition is being read off its constructor.
    defining: RefCell<HashSet<Scope>>,
    associations: RefCell<HashMap<NodeId, Scope>>,
    used: RefCell<HashSet<ObjectId>>,
    active: RefCell<Vec<u32>>,
    constructing: RefCell<HashMap<NodeId, u32>>,
    attached: RefCell<HashSet<NodeId>>,
    owners: RefCell<HashMap<NodeId, (Option<NodeId>, bool)>>,
    pub(crate) controls: RefCell<HashMap<NodeId, crate::internals::Control>>,
    /// The custom element reactions stack: one element queue per
    /// `[CEReactions]` member being run.
    stack: RefCell<Vec<Vec<NodeId>>>,
    /// The backup element queue, for reactions enqueued outside any member.
    backup: RefCell<Vec<NodeId>>,
    backup_scheduled: Cell<bool>,
    /// Author lifecycle callbacks can synchronously trigger more upgrades.
    reaction_depth: Cell<usize>,
    /// Each element's own reaction queue.
    queues: RefCell<HashMap<NodeId, VecDeque<Reaction>>>,
}

pub struct RegistryObject;
platform_object!(RegistryObject, CustomElementRegistry);
/// An unset registry is different from the default document registry.
/// The global case does not force creation of the singleton wrapper.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(crate) enum Scope {
    Global,
    Scoped(ObjectId),
    Null,
}

pub fn new_registry(cx: &mut Cx<'_>) -> ObjectId {
    cx.page.alloc(RegistryObject)
}

fn receiver(page: &PageState, id: ObjectId) -> Scope {
    if page.singletons.borrow().custom_elements == Some(id) {
        Scope::Global
    } else {
        Scope::Scoped(id)
    }
}

pub(crate) fn association(page: &PageState, dom: &Dom, node: NodeId) -> Scope {
    if let Some(&scope) = page.custom_elements.associations.borrow().get(&node) {
        return scope;
    }
    if dom.element(node).is_some_and(|e| e.defer_registry)
        || matches!(
            dom.kind(node),
            catpaw_dom::NodeKind::DocumentFragment(catpaw_dom::FragmentKind::ShadowRoot {
                defer_registry: true,
                ..
            })
        )
    {
        return Scope::Null;
    }
    let doc = dom.owner_document(node);
    if node != doc
        && let Some(&scope) = page.custom_elements.associations.borrow().get(&doc)
    {
        return scope;
    }
    if doc == dom.document() {
        Scope::Global
    } else {
        Scope::Null
    }
}

pub(crate) fn from_options(
    cx: &mut Cx<'_>,
    doc: NodeId,
    option: Option<Option<ObjectId>>,
) -> Fallible<Scope> {
    let default = association(cx.page, &cx.dom(), doc);
    let scope = match option {
        Some(Some(id)) => receiver(cx.page, id),
        Some(None) => Scope::Null,
        None => default,
    };
    if scope == Scope::Global && scope != default {
        return Err(Exception::not_supported(
            "The global registry belongs to another document",
        ));
    }
    retain_scope(cx, scope);
    Ok(scope)
}

fn retain_scope(cx: &mut Cx<'_>, scope: Scope) {
    if let Scope::Scoped(id) = scope
        && cx.page.custom_elements.used.borrow_mut().insert(id)
    {
        // A registry associated with a document or subtree has page lifetime.
        cx.pin(id);
    }
}

pub(crate) fn remember(page: &PageState, node: NodeId, scope: Scope) {
    if scope != Scope::Global {
        page.custom_elements.has_associations.set(true);
        page.custom_elements
            .associations
            .borrow_mut()
            .insert(node, scope);
    }
}

#[inline]
pub fn has_definitions(page: &PageState) -> bool {
    page.custom_elements.has_definitions.get()
}

pub fn drain_backup(cx: &mut Cx<'_>) {
    let registry = &cx.page.custom_elements;
    let queue = std::mem::take(&mut *registry.backup.borrow_mut());
    if !queue.is_empty() {
        invoke(cx, queue);
    }
}

pub fn registry_for_node(cx: &mut Cx<'_>, node: NodeId) -> Fallible<Option<ObjectId>> {
    node::check(cx, node)?;
    let scope = association(cx.page, &cx.dom(), node);
    match scope {
        Scope::Global => <Web as web::WindowImpl>::custom_elements(cx).map(Some),
        Scope::Scoped(id) => Ok(Some(id)),
        Scope::Null => Ok(None),
    }
}

/// A same-origin iframe document has a registry in the frame's
/// JavaScript realm. Only obtain its window through the live frame map.
pub fn registry_window(cx: &mut Cx<'_>, node: NodeId) -> Option<catpaw_js::WindowRef> {
    let doc = {
        let d = cx.dom();
        if !d.contains(node) {
            return None;
        }
        let doc = d.owner_document(node);
        if doc == d.document() || association(cx.page, &d, node) != Scope::Null {
            return None;
        }
        doc
    };
    crate::frames::document_window(cx, doc)
}

/// Parser-created nodes inherit the context's registry before upgrades.
pub(crate) fn associate_fragment(page: &PageState, root: NodeId, context: NodeId) {
    let in_template = page.dom.borrow().is_html_element(context, "template");
    let owner = page.dom.borrow().template_document();
    if in_template && let Some(owner) = owner {
        // The content target and any parsed children share an inert
        // owner. Its registry is null by default, not explicitly deferred.
        page.dom.borrow_mut().adopt_subtree(root, owner);
    }
    let dom = page.dom.borrow();
    let scope = if in_template {
        Scope::Null
    } else {
        association(page, &dom, context)
    };
    let mut pending = vec![(root, scope)];
    while let Some((root, scope)) = pending.pop() {
        for node in dom.descendants(root) {
            let Some(element) = dom.element(node) else {
                continue;
            };
            if Some(dom.owner_document(node)) != dom.template_document() || scope != Scope::Null {
                remember(
                    page,
                    node,
                    if element.defer_registry {
                        Scope::Null
                    } else {
                        scope
                    },
                );
            }
            if let Some(shadow) = element.shadow_root {
                pending.push((shadow, association(page, &dom, shadow)));
            }
            if let Some(fragment) = element.template_contents {
                pending.push((fragment, Scope::Null));
            }
        }
    }
}

pub(crate) fn copy_associations(
    page: &PageState,
    original: NodeId,
    copy: NodeId,
    override_scope: Option<Scope>,
) {
    // A shallow clone copies the attributes but, unlike clone_subtree,
    // doesn't copy the internal is value. Preserve it before looking up
    // the registry and queuing upgrades, even for the global registry.
    let mut dom = page.dom.borrow_mut();
    if dom.element(copy).is_some_and(|el| el.is_value.is_none())
        && let Some(is) = dom.element(original).and_then(|el| el.is_value.as_deref())
    {
        let is = is.to_owned();
        dom.set_is_value(copy, Some(is));
    }
    drop(dom);
    copy_associations_inner(page, original, copy, override_scope, false)
}

pub(crate) fn selectedcontent_associations(page: &PageState, original: NodeId, copy: NodeId) {
    copy_associations_inner(page, original, copy, None, true)
}

fn copy_associations_inner(
    page: &PageState,
    original: NodeId,
    copy: NodeId,
    override_scope: Option<Scope>,
    selectedcontent: bool,
) {
    let dom = page.dom.borrow();
    if !page.custom_elements.has_associations.get()
        && override_scope.is_none()
        && !dom.has_defer_registry()
        && (dom.owner_document(original) == dom.document()
            || Some(dom.owner_document(original)) == dom.template_document())
    {
        return;
    }
    let mut pairs = vec![(original, copy)];
    while let Some((from, to)) = pairs.pop() {
        pairs.extend(
            dom.children(from)
                .filter(|&n| !selectedcontent || !dom.excluded_from_selectedcontent(n))
                .zip(dom.children(to)),
        );
        if let (Some(a), Some(b)) = (dom.element(from), dom.element(to)) {
            if let (Some(old), Some(new)) = (a.shadow_root, b.shadow_root) {
                pairs.push((old, new));
            }
            if let (Some(old), Some(new)) = (a.template_contents, b.template_contents) {
                pairs.push((old, new));
            }
        }
        if !dom.is_element(to) && dom.shadow_host(to).is_none() {
            continue;
        }
        let scope = association(page, &dom, from);
        let selected = if matches!(scope, Scope::Scoped(_)) {
            scope
        } else {
            override_scope.unwrap_or(scope)
        };
        if selected == Scope::Null
            && Some(dom.owner_document(from)) == dom.template_document()
            && !page
                .custom_elements
                .associations
                .borrow()
                .contains_key(&from)
        {
            continue;
        }
        // Importing applies the destination registry even when the
        // source had an explicit parser-deferred marker. An ordinary
        // clone retains that marker and its null registry.
        if selected == Scope::Global && scope == Scope::Null && override_scope.is_some() {
            page.custom_elements.has_associations.set(true);
            page.custom_elements
                .associations
                .borrow_mut()
                .insert(to, selected);
        } else {
            remember(page, to, selected);
        }
    }
}

pub fn initialize(cx: &mut Cx<'_>, this: ObjectId, root: NodeId) -> Fallible<()> {
    node::check(cx, root)?;
    let page = cx.page;
    let scope = receiver(page, this);
    retain_scope(cx, scope);
    let dom = page.dom.borrow();
    if scope == Scope::Global
        && (matches!(dom.kind(root), catpaw_dom::NodeKind::Document(_))
            || association(page, &dom, dom.owner_document(root)) != scope)
    {
        return Err(Exception::not_supported(
            "The global registry cannot initialize this root",
        ));
    }
    if (dom.shadow_host(root).is_some()
        || matches!(dom.kind(root), catpaw_dom::NodeKind::Document(_)))
        && association(page, &dom, root) == Scope::Null
    {
        page.custom_elements
            .associations
            .borrow_mut()
            .insert(root, scope);
    }
    for el in dom.traverse(root) {
        if !dom.is_element(el) {
            continue;
        }
        if association(page, &dom, el) == Scope::Null {
            page.custom_elements
                .associations
                .borrow_mut()
                .insert(el, scope);
        }
        if association(page, &dom, el) == scope
            && let Some(index) = definition_for(page, &dom, el)
        {
            enqueue(page, el, Reaction::Upgrade(index));
        }
    }
    Ok(())
}

pub fn get_name(cx: &mut Cx<'_>, this: ObjectId, ctor: &Callback) -> Option<String> {
    let scope = receiver(cx.page, this);
    cx.page
        .custom_elements
        .definitions
        .borrow()
        .iter()
        .find(|d| d.scope == scope && cx.script.same_callback(&d.constructor, ctor))
        .map(|d| d.name.clone())
}

/// <https://html.spec.whatwg.org/multipage/custom-elements.html#valid-custom-element-name>
pub(crate) use catpaw_dom::html::is_valid_custom_element_name;

/// The definition for an element with `local_name` and `is` value, by index.
fn lookup(page: &PageState, scope: Scope, local_name: &str, is: Option<&str>) -> Option<u32> {
    let definitions = page.custom_elements.definitions.borrow();
    definitions
        .iter()
        .position(|d| {
            d.scope == scope && d.local_name == local_name && d.name == is.unwrap_or(local_name)
        })
        .map(|i| i as u32)
}

/// The definition an element in the tree would be upgraded by.
fn definition_for(page: &PageState, dom: &Dom, element: NodeId) -> Option<u32> {
    let data = dom.element(element)?;
    if !data.is_html() || data.custom_element_state != CustomElementState::Undefined {
        return None;
    }
    let is_attribute = data.attr("is").map(str::to_string);
    let is = data.is_value.as_deref().or(is_attribute.as_deref());
    lookup(page, association(page, dom, element), &data.name.local, is)
}

pub(crate) fn shadow_disabled(page: &PageState, dom: &Dom, node: NodeId) -> bool {
    let Some(element) = dom.element(node) else {
        return false;
    };
    let index = match element.custom_element_state {
        CustomElementState::Custom(index) => Some(index),
        _ => lookup(
            page,
            association(page, dom, node),
            &element.name.local,
            element.is_value.as_deref(),
        ),
    };
    index
        .and_then(|index| with_definition(page, index, |def| def.disable_shadow))
        .unwrap_or(false)
}

pub fn with_definition<R>(
    page: &PageState,
    index: u32,
    f: impl FnOnce(&Definition) -> R,
) -> Option<R> {
    page.custom_elements
        .definitions
        .borrow()
        .get(index as usize)
        .map(f)
}

/// During upgrade or synchronous creation, the active definition wins.
/// Direct constructor calls outside those algorithms use the global registry.
pub fn constructors(page: &PageState) -> Vec<(u32, Callback)> {
    let definitions = page.custom_elements.definitions.borrow();
    let mut result = Vec::new();
    if let Some(&index) = page.custom_elements.active.borrow().last() {
        result.push((index, definitions[index as usize].constructor.clone()));
    }
    result.extend(
        definitions
            .iter()
            .enumerate()
            .filter(|(_, d)| d.scope == Scope::Global)
            .map(|(i, d)| (i as u32, d.constructor.clone())),
    );
    result
}

// ---- reactions -------------------------------------------------------------

/// Opens a `[CEReactions]` scope: reactions enqueued inside it run when it
/// closes.
pub fn push_reactions(page: &PageState) {
    page.custom_elements.stack.borrow_mut().push(Vec::new());
}

/// Closes the innermost `[CEReactions]` scope and runs its reactions.
pub fn pop_reactions(cx: &mut Cx<'_>) {
    let queue = cx.page.custom_elements.stack.borrow_mut().pop();
    if let Some(queue) = queue {
        invoke(cx, queue);
    }
}

/// <https://html.spec.whatwg.org/multipage/custom-elements.html#enqueue-an-element-on-the-appropriate-element-queue>
fn enqueue_element(page: &PageState, element: NodeId) {
    let registry = &page.custom_elements;
    if let Some(queue) = registry.stack.borrow_mut().last_mut() {
        queue.push(element);
        return;
    }
    registry.backup.borrow_mut().push(element);
    if !registry.backup_scheduled.replace(true) {
        page.queue_microtask(|cx| {
            let registry = &cx.page.custom_elements;
            registry.backup_scheduled.set(false);
            let queue = std::mem::take(&mut *registry.backup.borrow_mut());
            invoke(cx, queue);
        });
    }
}

fn enqueue(page: &PageState, element: NodeId, reaction: Reaction) {
    page.custom_elements
        .queues
        .borrow_mut()
        .entry(element)
        .or_default()
        .push_back(reaction);
    enqueue_element(page, element);
}

/// Enqueues a lifecycle callback of the element's definition, if it has
/// one.
fn enqueue_callback(
    page: &PageState,
    element: NodeId,
    pick: impl FnOnce(&Definition) -> Option<Callback>,
    args: Vec<Value>,
) {
    let state = page
        .dom
        .borrow()
        .element(element)
        .map(|e| e.custom_element_state);
    let Some(CustomElementState::Custom(index)) = state else {
        return;
    };
    let Some(Some(callback)) = with_definition(page, index, pick) else {
        return;
    };
    enqueue(page, element, Reaction::Callback { callback, args });
}

/// Runs the reactions queued for each element of `queue`, in order.
fn invoke(cx: &mut Cx<'_>, queue: Vec<NodeId>) {
    if queue.is_empty() {
        return;
    }
    let state = &cx.page.custom_elements;
    let depth = state.reaction_depth.get();
    // A host callback re-enters the VM from the native stack. Keep a
    // separate bound from the VM's ordinary JS-call recursion limit.
    if depth >= 64 {
        let mut queues = state.queues.borrow_mut();
        for el in queue {
            queues.remove(&el);
        }
        let message = "RangeError: Maximum custom element reaction depth exceeded";
        let mut errors = cx.page.errors.borrow_mut();
        if errors.last().is_none_or(|s| s != message) {
            errors.push(message.to_owned());
        }
        return;
    }
    state.reaction_depth.set(depth + 1);
    for element in queue {
        loop {
            let next = cx
                .page
                .custom_elements
                .queues
                .borrow_mut()
                .get_mut(&element)
                .and_then(VecDeque::pop_front);
            let Some(reaction) = next else {
                cx.page.custom_elements.queues.borrow_mut().remove(&element);
                break;
            };
            let result = match reaction {
                Reaction::Upgrade(index) => upgrade(cx, element, index),
                Reaction::Callback { callback, args } => cx
                    .script
                    .call(&callback, &Value::Node(element), &args)
                    .map(drop),
            };
            if let Err(e) = result {
                cx.report_exception(&e);
            }
        }
    }
    state.reaction_depth.set(depth);
}

/// <https://html.spec.whatwg.org/multipage/custom-elements.html#concept-upgrade-an-element>
fn upgrade(cx: &mut Cx<'_>, element: NodeId, index: u32) -> Fallible<()> {
    let page = cx.page;
    let (attributes, connected) = {
        let mut dom = page.dom.borrow_mut();
        let connected = dom.is_connected(element);
        let Some(data) = dom.element(element) else {
            return Ok(());
        };
        if data.custom_element_state != CustomElementState::Undefined {
            return Ok(());
        }
        let attributes = data.attrs.clone();
        // Failed until the constructor says otherwise.
        dom.set_custom_element_state(element, CustomElementState::Failed);
        (attributes, connected)
    };
    let constructor = {
        let mut definitions = page.custom_elements.definitions.borrow_mut();
        let Some(definition) = definitions.get_mut(index as usize) else {
            return Ok(());
        };
        definition.construction_stack.push(Some(element));
        definition.constructor.clone()
    };
    // The callbacks for what the element already has run once it is
    // constructed; the constructor sees the element in place.
    for attribute in &attributes {
        attribute_changed_after(page, element, index, attribute, None);
    }
    if connected {
        enqueue_connected(page, element, index);
    }

    cx.page.custom_elements.active.borrow_mut().push(index);
    page.custom_elements
        .constructing
        .borrow_mut()
        .insert(element, index);
    let form_associated = with_definition(page, index, |d| d.form_associated).unwrap_or(false);
    if form_associated && let Some(e) = page.dom.borrow_mut().element_mut(element) {
        e.form_associated = true;
    }
    let result = cx.script.construct(&constructor, &[]);
    page.custom_elements
        .constructing
        .borrow_mut()
        .remove(&element);
    cx.page.custom_elements.active.borrow_mut().pop();
    page.custom_elements
        .definitions
        .borrow_mut()
        .get_mut(index as usize)
        .map(|d| d.construction_stack.pop());
    let result = match result {
        Ok(Value::Node(constructed)) if constructed == element => Ok(()),
        Ok(_) => Err(Exception::type_error(
            "The custom element constructor did not return the element being upgraded",
        )),
        Err(e) => Err(e),
    };
    if result.is_err() {
        // What was queued for the element is dropped with it.
        page.custom_elements.queues.borrow_mut().remove(&element);
        if form_associated && let Some(e) = page.dom.borrow_mut().element_mut(element) {
            e.form_associated = false;
        }
        return result;
    }
    page.dom
        .borrow_mut()
        .set_custom_element_state(element, CustomElementState::Custom(index));
    if form_associated {
        update_form(page, element);
    }
    Ok(())
}

fn enqueue_connected(page: &PageState, element: NodeId, index: u32) {
    let callback = with_definition(page, index, |d| d.connected.clone()).flatten();
    if let Some(callback) = callback {
        enqueue(
            page,
            element,
            Reaction::Callback {
                callback,
                args: Vec::new(),
            },
        );
    }
}

/// Enqueues `attributeChangedCallback` for `attribute`, if it is observed.
fn attribute_changed_after(
    page: &PageState,
    element: NodeId,
    index: u32,
    attribute: &Attr,
    old: Option<&str>,
) {
    let callback = with_definition(page, index, |d| {
        let observed = d
            .observed_attributes
            .iter()
            .any(|name| name == &*attribute.name.local);
        observed.then(|| d.attribute_changed.clone()).flatten()
    })
    .flatten();
    let Some(callback) = callback else {
        return;
    };
    let namespace = (!attribute.name.ns.is_empty()).then(|| attribute.name.ns.to_string());
    let args = vec![
        Value::String(attribute.name.local.to_string()),
        old.map_or(Value::Null, |v| Value::String(v.to_string())),
        Value::String(attribute.value.to_string()),
        namespace.map_or(Value::Null, Value::String),
    ];
    enqueue(page, element, Reaction::Callback { callback, args });
}

// ---- hooks ----------------------------------------------------------------

/// Called when `element` is (or may be) a custom element in a tree that
/// was just inserted into the document, in tree order.
fn try_upgrade_or_connect(page: &PageState, dom: &Dom, element: NodeId) {
    let Some(data) = dom.element(element) else {
        return;
    };
    match data.custom_element_state {
        CustomElementState::Custom(index) => {
            enqueue_connected(page, element, index);
            if data.form_associated {
                update_form(page, element);
            }
        }
        CustomElementState::Undefined => {
            if let Some(index) = definition_for(page, dom, element) {
                enqueue(page, element, Reaction::Upgrade(index));
            }
        }
        CustomElementState::Failed => {}
    }
}

/// Called after `nodes` were inserted into the document.
pub(crate) fn nodes_inserted(page: &PageState, nodes: &[NodeId]) {
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let dom = page.dom.borrow();
    for &node in nodes {
        for descendant in dom.shadow_including_tree(node) {
            try_upgrade_or_connect(page, &dom, descendant);
        }
    }
}

/// Move callbacks run in tree order after the move is complete. A custom
/// element without its own move callback keeps the legacy callback pair.
pub(crate) fn subtree_moved(page: &PageState, node: NodeId) {
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let dom = page.dom.borrow();
    for element in dom.shadow_including_tree(node) {
        let Some(CustomElementState::Custom(index)) =
            dom.element(element).map(|e| e.custom_element_state)
        else {
            continue;
        };
        if dom.element(element).is_some_and(|e| e.form_associated) {
            update_form(page, element);
        }
        if let Some(Some(callback)) = with_definition(page, index, |d| d.connected_move.clone()) {
            enqueue(
                page,
                element,
                Reaction::Callback {
                    callback,
                    args: Vec::new(),
                },
            );
        } else {
            enqueue_callback(page, element, |d| d.disconnected.clone(), Vec::new());
            enqueue_callback(page, element, |d| d.connected.clone(), Vec::new());
        }
    }
}

/// Called before `node` is removed from the document.
pub(crate) fn subtree_removed(page: &PageState, node: NodeId) {
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let custom: Vec<NodeId> = {
        let dom = page.dom.borrow();
        dom.shadow_including_tree(node)
            .filter(|&n| {
                dom.element(n).is_some_and(|e| {
                    matches!(e.custom_element_state, CustomElementState::Custom(_))
                })
            })
            .collect()
    };
    for element in custom {
        enqueue_callback(page, element, |d| d.disconnected.clone(), Vec::new());
    }
}

/// Called after `node` was adopted into another document.
pub(crate) fn subtree_adopted(page: &PageState, node: NodeId, old: NodeId, new: NodeId) {
    if old != new {
        let d = page.dom.borrow();
        let mut assigned = page.custom_elements.associations.borrow_mut();
        for n in d.shadow_including_tree(node) {
            if !d.is_element(n) && d.shadow_host(n).is_none() {
                continue;
            }
            if matches!(assigned.get(&n), Some(Scope::Scoped(_))) {
                continue;
            }
            // Adoption preserves a scoped registry, but global and
            // null cases follow the destination's associated window.
            if new != d.document() {
                assigned.insert(n, Scope::Null);
            } else if d.element(n).is_some_and(|e| e.defer_registry) || assigned.contains_key(&n) {
                assigned.insert(n, Scope::Global);
            }
        }
    }
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let custom: Vec<NodeId> = {
        let dom = page.dom.borrow();
        dom.shadow_including_tree(node)
            .filter(|&n| {
                dom.element(n).is_some_and(|e| {
                    matches!(e.custom_element_state, CustomElementState::Custom(_))
                })
            })
            .collect()
    };
    for element in custom {
        enqueue_callback(
            page,
            element,
            |d| d.adopted.clone(),
            vec![Value::Node(old), Value::Node(new)],
        );
    }
}

/// Called after an attribute of `element` changed; `new` is `None` when
/// it was removed.
pub(crate) fn attribute_changed(
    page: &PageState,
    element: NodeId,
    local: &str,
    namespace: Option<&str>,
    old: Option<&str>,
    new: Option<&str>,
) {
    let state = page
        .dom
        .borrow()
        .element(element)
        .map(|e| e.custom_element_state);
    let Some(CustomElementState::Custom(index)) = state else {
        return;
    };
    if namespace.is_none() && matches!(local, "form" | "disabled") {
        update_form(page, element);
    }
    let callback = with_definition(page, index, |d| {
        let observed = d.observed_attributes.iter().any(|name| name == local);
        observed.then(|| d.attribute_changed.clone()).flatten()
    })
    .flatten();
    let Some(callback) = callback else {
        return;
    };
    let args = vec![
        Value::String(local.to_string()),
        old.map_or(Value::Null, |v| Value::String(v.to_string())),
        new.map_or(Value::Null, |v| Value::String(v.to_string())),
        namespace.map_or(Value::Null, |ns| Value::String(ns.to_string())),
    ];
    enqueue(page, element, Reaction::Callback { callback, args });
}

/// Called with elements the parser inserted.
pub(crate) fn parser_inserted(page: &PageState, nodes: &[NodeId]) {
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let dom = page.dom.borrow();
    for &node in nodes {
        if dom.is_connected(node) {
            try_upgrade_or_connect(page, &dom, node);
        }
    }
}

/// Called with a freshly cloned or fragment-parsed subtree: elements with
/// a definition are upgraded, connected or not.
pub(crate) fn subtree_created(page: &PageState, root: NodeId) {
    if page.custom_elements.definitions.borrow().is_empty() {
        return;
    }
    let dom = page.dom.borrow();
    for element in dom.shadow_including_tree(root) {
        if let Some(index) = definition_for(page, &dom, element) {
            enqueue(page, element, Reaction::Upgrade(index));
        }
    }
}

pub fn attach_internals(cx: &mut Cx<'_>, node: NodeId) -> Fallible<bool> {
    node::check(cx, node)?;
    let page = cx.page;
    let invalid = || {
        Exception::not_supported("Element internals require an eligible autonomous custom element")
    };
    let index = match cx
        .dom()
        .element(node)
        .ok_or_else(invalid)?
        .custom_element_state
    {
        CustomElementState::Custom(index) => index,
        _ => *page
            .custom_elements
            .constructing
            .borrow()
            .get(&node)
            .ok_or_else(invalid)?,
    };
    let form = with_definition(page, index, |d| {
        (d.is_autonomous() && !d.disable_internals).then_some(d.form_associated)
    })
    .flatten()
    .ok_or_else(invalid)?;
    if !page.custom_elements.attached.borrow_mut().insert(node) {
        return Err(invalid());
    }
    Ok(form)
}

pub(crate) fn forms_detached(page: &PageState, root: NodeId) {
    if page.custom_elements.owners.borrow().is_empty() {
        return;
    }
    let dom = page.dom.borrow();
    for el in dom.shadow_including_tree(root) {
        if dom.element(el).is_some_and(|e| e.form_associated) {
            update_form(page, el);
        }
    }
}

pub(crate) fn update_form(page: &PageState, node: NodeId) {
    let dom = page.dom.borrow();
    if !dom.element(node).is_some_and(|e| e.form_associated) {
        return;
    }
    let form = crate::forms::form_owner(&dom, node);
    let disabled = crate::forms::is_disabled(&dom, node);
    let old = page
        .custom_elements
        .owners
        .borrow_mut()
        .insert(node, (form, disabled))
        .unwrap_or_default();
    if old.0 != form {
        enqueue_callback(
            page,
            node,
            |d| d.form_callback.clone(),
            vec![form.map_or(Value::Null, Value::Node)],
        );
    }
    if old.1 != disabled {
        enqueue_callback(
            page,
            node,
            |d| d.disabled_callback.clone(),
            vec![Value::Bool(disabled)],
        );
    }
}

pub(crate) fn reset_control(page: &PageState, node: NodeId) {
    enqueue_callback(page, node, |d| d.reset_callback.clone(), Vec::new());
}

// ---- creation -------------------------------------------------------------

/// Makes the element a custom element constructor's `super()` call stands
/// for when there is no element being upgraded: a new one of the
/// definition's kind.
pub fn create_for_constructor(cx: &mut Cx<'_>, index: u32, document: NodeId) -> Option<NodeId> {
    let (local_name, is, scope, form_associated) = with_definition(cx.page, index, |d| {
        let is = (!d.is_autonomous()).then(|| d.name.clone());
        (d.local_name.clone(), is, d.scope, d.form_associated)
    })?;
    let mut dom = cx.dom_mut();
    let name = QualName::new(None, ns!(html), LocalName::from(local_name));
    let element = node::create_element_node(&mut dom, name);
    remember(cx.page, element, scope);
    dom.set_custom_element_state(element, CustomElementState::Custom(index));
    dom.set_is_value(element, is);
    if form_associated && let Some(e) = dom.element_mut(element) {
        e.form_associated = true;
    }
    dom.adopt_subtree(element, document);
    Some(element)
}

/// The construction stack entry a `super()` call claims: the element
/// being upgraded, or `None` when the constructor is making a new one.
pub fn claim_construction(page: &PageState, index: u32) -> Result<Option<NodeId>, Exception> {
    let mut definitions = page.custom_elements.definitions.borrow_mut();
    let Some(definition) = definitions.get_mut(index as usize) else {
        return Ok(None);
    };
    match definition.construction_stack.last_mut() {
        None => Ok(None),
        Some(entry) => match entry.take() {
            Some(element) => Ok(Some(element)),
            None => Err(Exception::type_error(
                "The custom element constructor was called again for an element already constructed",
            )),
        },
    }
}

/// Creates an element of a defined kind the way `createElement()` does:
/// by running the constructor. A constructor that misbehaves leaves an
/// `HTMLUnknownElement` that failed to upgrade.
pub(crate) fn create_synchronously(
    cx: &mut Cx<'_>,
    document: NodeId,
    local_name: &str,
    is: Option<&str>,
    scope: Scope,
) -> Option<NodeId> {
    let index = lookup(cx.page, scope, local_name, is)?;
    let constructor = with_definition(cx.page, index, |d| d.constructor.clone())?;
    cx.page.custom_elements.active.borrow_mut().push(index);
    let result = cx.script.construct(&constructor, &[]);
    cx.page.custom_elements.active.borrow_mut().pop();
    let checked = result.and_then(|value| {
        let Value::Node(element) = value else {
            return Err(Exception::type_error(
                "The custom element constructor did not return an element",
            ));
        };
        let dom = cx.dom();
        let data = dom
            .element(element)
            .ok_or_else(|| Exception::type_error("The constructor did not return an element"))?;
        let well_formed = data.is_html()
            && &*data.name.local == local_name
            && data.attrs.is_empty()
            && !dom.has_children(element)
            && dom.parent(element).is_none();
        if !well_formed {
            return Err(Exception::not_supported(
                "The custom element constructor returned an element that is not a fresh one of its kind",
            ));
        }
        Ok(element)
    });
    match checked {
        Ok(element) => {
            cx.dom_mut().adopt_subtree(element, document);
            Some(element)
        }
        Err(e) => {
            cx.report_exception(&e);
            let mut dom = cx.dom_mut();
            let name = QualName::new(None, ns!(html), LocalName::from(local_name));
            let element = node::create_element_node(&mut dom, name);
            dom.set_custom_element_state(element, CustomElementState::Failed);
            remember(cx.page, element, scope);
            dom.set_is_value(element, is.map(str::to_string));
            dom.adopt_subtree(element, document);
            Some(element)
        }
    }
}

/// Whether a failed custom element is an `HTMLUnknownElement`.
pub(crate) fn interface_of_failed(dom: &Dom, element: NodeId) -> Option<InterfaceId> {
    let data = dom.element(element)?;
    (data.custom_element_state == CustomElementState::Failed
        && data.is_value.is_none()
        && data.is_html())
    .then_some(InterfaceId::HTMLUnknownElement)
}

// ---- the registry interface ------------------------------------------------

fn lifecycle(cx: &mut Cx<'_>, prototype: &Value, name: &str) -> Fallible<Option<Callback>> {
    let value = cx.script.get_property(prototype, name)?;
    if matches!(value, Value::Undefined) {
        return Ok(None);
    }
    cx.script.as_callback(&value).map(Some).ok_or_else(|| {
        Exception::type_error(format!(
            "The {name} of the custom element is not a function"
        ))
    })
}

impl web::CustomElementRegistryImpl for Web {
    fn define(
        cx: &mut Cx<'_>,
        this: ObjectId,
        name: String,
        constructor: Callback,
        options: web::ElementDefinitionOptions,
    ) -> Fallible<()> {
        let page = cx.page;
        let scope = receiver(page, this);
        if !cx.script.is_constructor(&constructor) {
            return Err(Exception::type_error(
                "The custom element constructor is not a constructor",
            ));
        }
        if !is_valid_custom_element_name(&name) {
            return Err(Exception::syntax(format!(
                "'{name}' is not a valid custom element name"
            )));
        }
        {
            let definitions = page.custom_elements.definitions.borrow();
            if definitions
                .iter()
                .any(|d| d.scope == scope && d.name == name)
            {
                return Err(Exception::not_supported(format!(
                    "A custom element named '{name}' has already been defined"
                )));
            }
        }
        for d in page
            .custom_elements
            .definitions
            .borrow()
            .iter()
            .filter(|d| d.scope == scope)
        {
            if cx.script.same_callback(&d.constructor, &constructor) {
                return Err(Exception::not_supported(
                    "The constructor has already been used to define a custom element",
                ));
            }
        }
        let local_name = match options.extends {
            None => name.clone(),
            Some(extends) => {
                if is_valid_custom_element_name(&extends) {
                    return Err(Exception::not_supported(format!(
                        "'{extends}' is itself a custom element name and cannot be extended"
                    )));
                }
                let known = InterfaceId::for_html_tag(&extends).is_some()
                    || crate::html_names::is_known_html_element(&extends);
                if !known {
                    return Err(Exception::not_supported(format!(
                        "'{extends}' is not an HTML element that can be extended"
                    )));
                }
                extends
            }
        };
        if !page.custom_elements.defining.borrow_mut().insert(scope) {
            return Err(Exception::not_supported(
                "A custom element is already being defined",
            ));
        }

        let read = (|| -> Fallible<Definition> {
            let class = Value::Callback(constructor.clone());
            let prototype = cx.script.get_property(&class, "prototype")?;
            if !matches!(
                prototype,
                Value::Opaque(_) | Value::Object(_) | Value::Callback(_)
            ) {
                return Err(Exception::type_error(
                    "The custom element constructor's prototype is not an object",
                ));
            }
            let connected = lifecycle(cx, &prototype, "connectedCallback")?;
            let disconnected = lifecycle(cx, &prototype, "disconnectedCallback")?;
            let connected_move = lifecycle(cx, &prototype, "connectedMoveCallback")?;
            let adopted = lifecycle(cx, &prototype, "adoptedCallback")?;
            let attribute_changed = lifecycle(cx, &prototype, "attributeChangedCallback")?;
            let mut observed_attributes = Vec::new();
            if attribute_changed.is_some() {
                let observed = cx.script.get_property(&class, "observedAttributes")?;
                if !matches!(observed, Value::Undefined) {
                    observed_attributes = cx.script.to_string_sequence(&observed)?;
                }
            }
            let disabled = cx.script.get_property(&class, "disabledFeatures")?;
            let disabled = if disabled.is_undefined() {
                Vec::new()
            } else {
                cx.script.to_string_sequence(&disabled)?
            };
            let form_associated = local_name == name
                && match cx.script.get_property(&class, "formAssociated")? {
                    Value::Undefined | Value::Null => false,
                    Value::Bool(v) => v,
                    Value::Number(n) => n != 0. && !n.is_nan(),
                    Value::String(s) => !s.is_empty(),
                    _ => true,
                };
            let mut form_hook = |name| {
                if form_associated {
                    lifecycle(cx, &prototype, name)
                } else {
                    Ok(None)
                }
            };
            let form_callback = form_hook("formAssociatedCallback")?;
            let reset_callback = form_hook("formResetCallback")?;
            let disabled_callback = form_hook("formDisabledCallback")?;
            Ok(Definition {
                scope,
                form_associated,
                form_callback,
                reset_callback,
                disabled_callback,
                disable_shadow: disabled.iter().any(|s| s == "shadow"),
                disable_internals: disabled.iter().any(|s| s == "internals"),
                name: name.clone(),
                local_name: local_name.clone(),
                constructor: constructor.clone(),
                observed_attributes,
                connected,
                disconnected,
                connected_move,
                adopted,
                attribute_changed,
                construction_stack: Vec::new(),
            })
        })();
        page.custom_elements.defining.borrow_mut().remove(&scope);
        let definition = read?;
        if scope == Scope::Global && definition.disable_shadow {
            cx.dom_mut().disable_shadow_for(name.clone());
        }
        retain_scope(cx, scope);

        page.custom_elements.has_definitions.set(true);
        page.custom_elements
            .definitions
            .borrow_mut()
            .push(definition);
        // Elements already in the document are upgraded, in tree order.
        let candidates: Vec<NodeId> = {
            let dom = page.dom.borrow();
            dom.shadow_including_tree(dom.document())
                .filter(|&n| {
                    association(page, &dom, n) == scope
                        && dom.element(n).is_some_and(|e| {
                            e.is_html()
                                && *e.name.local == *local_name
                                && e.custom_element_state == CustomElementState::Undefined
                                && (local_name == name
                                    || e.is_value.as_deref() == Some(&name)
                                    || e.attr("is") == Some(&name))
                        })
                })
                .collect()
        };
        for element in candidates {
            let dom = page.dom.borrow();
            if let Some(index) = definition_for(page, &dom, element) {
                drop(dom);
                enqueue(page, element, Reaction::Upgrade(index));
            }
        }
        let waiting = page
            .custom_elements
            .when_defined
            .borrow_mut()
            .remove(&(scope, name));
        for promise in waiting.unwrap_or_default() {
            cx.script
                .resolve_promise(&promise, Value::Callback(constructor.clone()));
        }
        Ok(())
    }

    fn get(cx: &mut Cx<'_>, this: ObjectId, name: String) -> Fallible<Option<Callback>> {
        let definitions = cx.page.custom_elements.definitions.borrow();
        Ok(definitions
            .iter()
            .find(|d| d.scope == receiver(cx.page, this) && d.name == name)
            .map(|d| d.constructor.clone()))
    }

    fn when_defined(cx: &mut Cx<'_>, this: ObjectId, name: String) -> Fallible<PromiseRef> {
        let promise = cx.script.new_promise();
        if !is_valid_custom_element_name(&name) {
            cx.script.reject_promise(
                &promise,
                Exception::syntax(format!("'{name}' is not a valid custom element name")),
            );
            return Ok(promise);
        }
        let defined = cx
            .page
            .custom_elements
            .definitions
            .borrow()
            .iter()
            .find(|d| d.scope == receiver(cx.page, this) && d.name == name)
            .map(|d| d.constructor.clone());
        match defined {
            Some(constructor) => cx
                .script
                .resolve_promise(&promise, Value::Callback(constructor)),
            None => cx
                .page
                .custom_elements
                .when_defined
                .borrow_mut()
                .entry((receiver(cx.page, this), name))
                .or_default()
                .push(promise.clone()),
        }
        Ok(promise)
    }

    fn upgrade(cx: &mut Cx<'_>, this: ObjectId, root: NodeId) -> Fallible<()> {
        node::check(cx, root)?;
        let scope = receiver(cx.page, this);
        let dom = cx.dom();
        for el in dom.shadow_including_tree(root) {
            if association(cx.page, &dom, el) == scope
                && let Some(index) = definition_for(cx.page, &dom, el)
            {
                enqueue(cx.page, el, Reaction::Upgrade(index));
            }
        }
        Ok(())
    }
}
