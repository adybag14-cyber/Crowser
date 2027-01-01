//! HTML dialogs, popovers and their invokers. Transitions can dispatch script.
//! Keep DOM borrows short and recheck the preconditions after every such step.
use crate::{
    element, event_loop,
    events::{self, Event, EventData},
    node,
    page::Cx,
};
use catpaw_dom::{Dom, NodeId};
use catpaw_js::{EventTargetRef, Exception, Fallible};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct Overlays {
    dialogs: Vec<NodeId>,
    previous: HashMap<NodeId, Option<NodeId>>,
    invokers: HashMap<NodeId, NodeId>,
    values: HashMap<NodeId, String>,
    closing: HashSet<NodeId>,
    requesting: HashSet<NodeId>,
    pending: HashMap<NodeId, (bool, u64)>,
    serial: u64,
    targets: HashMap<(NodeId, &'static str), NodeId>,
}

fn invalid(message: &str) -> Exception {
    Exception::dom("InvalidStateError", message)
}

pub fn closed_by(dom: &Dom, el: NodeId) -> &'static str {
    let value = dom.attr(el, "closedby").unwrap_or_default();
    ["none", "any", "closerequest"]
        .into_iter()
        .find(|s| s.eq_ignore_ascii_case(value))
        .unwrap_or(if dom.top_layer().contains(&(el, true)) {
            "closerequest"
        } else {
            "none"
        })
}

pub fn return_value(cx: &Cx<'_>, el: NodeId) -> String {
    cx.page
        .overlays
        .borrow()
        .values
        .get(&el)
        .cloned()
        .unwrap_or_default()
}

pub fn set_return_value(cx: &Cx<'_>, el: NodeId, value: String) {
    cx.page.overlays.borrow_mut().values.insert(el, value);
}

fn mode(value: &str) -> &'static str {
    if value.is_empty() || value.eq_ignore_ascii_case("auto") {
        "auto"
    } else if value.eq_ignore_ascii_case("hint") {
        "hint"
    } else {
        "manual"
    }
}

pub fn popover(dom: &Dom, el: NodeId) -> Option<&'static str> {
    dom.attr(el, "popover").map(mode)
}

fn shown(dom: &Dom, el: NodeId) -> bool {
    dom.top_layer().contains(&(el, false))
}

fn send(cx: &mut Cx<'_>, el: NodeId, name: &str, cancelable: bool, data: EventData) -> bool {
    let mut event = Event::new(name, false, cancelable, cx.page.clock.peek());
    event.trusted = true;
    event.composed = name == "command";
    event.data = data;
    let id = cx.page.alloc(event);
    cx.pin(id);
    let proceed = events::dispatch(cx, EventTargetRef::Node(el), id);
    cx.unpin(id);
    proceed
}

fn before(cx: &mut Cx<'_>, el: NodeId, new: bool, source: Option<NodeId>) -> bool {
    send(
        cx,
        el,
        "beforetoggle",
        new,
        EventData::Toggle {
            old: !new,
            new,
            source,
        },
    )
}

fn schedule(cx: &Cx<'_>, el: NodeId, new: bool, source: Option<NodeId>) {
    // Coalescing preserves the first old state, but uses the last task's
    // position in the queue and its source.
    let (old, serial) = {
        let mut state = cx.page.overlays.borrow_mut();
        state.serial += 1;
        let serial = state.serial;
        let old = state.pending.get(&el).map_or(!new, |&(old, _)| old);
        state.pending.insert(el, (old, serial));
        (old, serial)
    };
    event_loop::queue_task(cx.page, "toggle", move |cx| {
        if cx.page.overlays.borrow().pending.get(&el) != Some(&(old, serial)) {
            return;
        }
        cx.page.overlays.borrow_mut().pending.remove(&el);
        if cx.dom().contains(el) {
            send(
                cx,
                el,
                "toggle",
                false,
                EventData::Toggle { old, new, source },
            );
        }
    });
}

fn focus(cx: &mut Cx<'_>, el: NodeId, dialog: bool) {
    let target = {
        let dom = cx.dom();
        if !dom.contains(el) || !dom.is_connected(el) {
            return;
        }
        let mut candidate = None;
        let mut scope = el;
        // Autofocus is local to each focus-delegating scope. A nested
        // tree's autofocus cannot jump over an earlier eligible host.
        loop {
            let delegates = |n| {
                dom.element(n)
                    .and_then(|e| e.shadow_root)
                    .filter(|&shadow| {
                        matches!(
                            dom.kind(shadow),
                            catpaw_dom::NodeKind::DocumentFragment(
                                catpaw_dom::FragmentKind::ShadowRoot {
                                    delegates_focus: true,
                                    ..
                                }
                            )
                        )
                    })
            };
            let mut first = None;
            let mut auto = None;
            for id in std::iter::once(scope).chain(dom.descendants(scope)) {
                if !dom.is_element(id) || dom.inert(id) {
                    continue;
                }
                let focusable = element::is_focusable(&dom, id);
                let host = delegates(id).is_some();
                if !host && !focusable {
                    continue;
                }
                if dom.attr(id, "autofocus").is_some() {
                    auto = Some(id);
                    break;
                }
                if id != scope {
                    first.get_or_insert(id);
                }
            }
            let target = if dialog || scope != el {
                auto.or(first)
            } else {
                auto
            };
            let Some(id) = target else {
                break;
            };
            if element::is_focusable(&dom, id) {
                candidate = Some(id);
            }
            if let Some(shadow) = delegates(id) {
                scope = shadow;
            } else {
                break;
            }
        }
        candidate.or_else(|| (dialog && element::is_focusable(&dom, el)).then_some(el))
    };
    if target.is_some() {
        element::move_focus(cx, target);
    }
}

fn restore(cx: &mut Cx<'_>, el: NodeId, previous: Option<NodeId>, modal: bool) {
    let current = cx.page.document_state.borrow().focused;
    if !modal && !current.is_some_and(|n| cx.dom().shadow_contains(el, n)) {
        return;
    }
    let target = previous.filter(|&p| cx.dom().contains(p) && element::is_focusable(&cx.dom(), p));
    if target.is_some() {
        element::move_focus(cx, target);
    } else {
        queue_focus_fixup(cx, el);
    }
}

fn queue_focus_fixup(cx: &Cx<'_>, el: NodeId) {
    event_loop::queue_task(cx.page, "focus fixup", move |cx| {
        let focused = cx.page.document_state.borrow().focused;
        if focused.is_some_and(|id| {
            cx.dom().shadow_contains(el, id) && !element::is_focusable(&cx.dom(), id)
        }) {
            element::move_focus(cx, None);
        }
    });
}

pub fn show(cx: &mut Cx<'_>, el: NodeId, modal: bool, source: Option<NodeId>) -> Fallible<()> {
    node::check(cx, el)?;
    {
        let dom = cx.dom();
        if dom.attr(el, "open").is_some() {
            if modal != dom.top_layer().contains(&(el, true)) {
                return Err(invalid("The dialog is already open in a different mode"));
            }
            return Ok(());
        }
        if modal && (!dom.is_connected(el) || shown(&dom, el)) {
            return Err(invalid(
                "A modal dialog must be connected and not showing as a popover",
            ));
        }
    }
    if !before(cx, el, true, source) {
        return Ok(());
    }
    {
        let dom = cx.dom();
        if !dom.contains(el)
            || dom.attr(el, "open").is_some()
            || (modal && (!dom.is_connected(el) || shown(&dom, el)))
        {
            return Ok(());
        }
    }
    let previous = cx.page.document_state.borrow().focused;
    element::set_attr(cx, el, "open", String::new())?;
    cx.page.overlays.borrow_mut().previous.insert(el, previous);
    if modal {
        cx.dom_mut().set_layer(el, Some(true));
    }
    schedule(cx, el, true, source);
    dismiss(cx, el, None, false);
    if cx.dom().attr(el, "open").is_some() {
        focus(cx, el, true);
    }
    Ok(())
}

pub fn close(
    cx: &mut Cx<'_>,
    el: NodeId,
    value: Option<String>,
    request: bool,
    source: Option<NodeId>,
) {
    if !cx.dom().contains(el) || cx.dom().attr(el, "open").is_none() {
        return;
    }
    if request {
        if !cx.page.overlays.borrow_mut().requesting.insert(el) {
            return;
        }
        let proceed = events::fire(cx, EventTargetRef::Node(el), "cancel", false, true);
        cx.page.overlays.borrow_mut().requesting.remove(&el);
        if !proceed {
            return;
        }
    }
    if cx.dom().attr(el, "open").is_none() {
        return;
    }
    finish_close(cx, el, value, source, false);
}

fn finish_close(
    cx: &mut Cx<'_>,
    el: NodeId,
    value: Option<String>,
    source: Option<NodeId>,
    removed: bool,
) {
    if !cx.page.overlays.borrow_mut().closing.insert(el) {
        return;
    }
    let modal = cx.dom().top_layer().contains(&(el, true));
    before(cx, el, false, source);
    if !removed && cx.dom().attr(el, "open").is_some() {
        element::remove_attr(cx, el, "open");
    }
    if modal {
        cx.dom_mut().set_layer(el, None);
    }
    let previous = {
        let mut state = cx.page.overlays.borrow_mut();
        state.dialogs.retain(|&id| id != el);
        state.closing.remove(&el);
        if let Some(value) = value {
            state.values.insert(el, value);
        }
        state.previous.remove(&el).flatten()
    };
    schedule(cx, el, false, source);
    if !removed {
        restore(cx, el, previous, modal);
    }
    event_loop::queue_task(cx.page, "dialog close", move |cx| {
        if cx.dom().contains(el) {
            events::fire(cx, EventTargetRef::Node(el), "close", false, false);
        }
    });
}

fn check_popover(dom: &Dom, el: NodeId) -> Fallible<&'static str> {
    let mode = popover(dom, el)
        .ok_or_else(|| Exception::dom("NotSupportedError", "Missing popover attribute"))?;
    if !dom.is_connected(el) || dom.top_layer().contains(&(el, true)) {
        return Err(invalid("A popover must be connected and nonmodal"));
    }
    Ok(mode)
}

/// hidePopover checks the attribute before visibility. A hidden popover
/// needs no further validation, including after removal from the tree.
pub fn hide_popover(cx: &mut Cx<'_>, el: NodeId) -> Fallible<()> {
    node::check(cx, el)?;
    if popover(&cx.dom(), el).is_none() {
        return Err(Exception::dom(
            "NotSupportedError",
            "Missing popover attribute",
        ));
    }
    hide(cx, el, true, None);
    Ok(())
}

pub fn toggle(
    cx: &mut Cx<'_>,
    el: NodeId,
    force: Option<bool>,
    source: Option<NodeId>,
) -> Fallible<bool> {
    node::check(cx, el)?;
    check_popover(&cx.dom(), el)?;
    let open = shown(&cx.dom(), el);
    if force == Some(open) {
        return Ok(open);
    }
    if open {
        hide(cx, el, true, source);
    } else if before(cx, el, true, source) {
        let kind = check_popover(&cx.dom(), el)?;
        if shown(&cx.dom(), el) {
            return Ok(true);
        }
        if kind != "manual" {
            dismiss(cx, el, source, kind == "hint");
            if check_popover(&cx.dom(), el)? != kind {
                return Err(invalid("Popover changed during dismissal"));
            }
            if shown(&cx.dom(), el) {
                return Ok(true);
            }
        }
        let previous = cx.page.document_state.borrow().focused;
        cx.dom_mut().set_layer(el, Some(false));
        if let Some(source) = source {
            cx.page.overlays.borrow_mut().invokers.insert(el, source);
        }
        if kind != "manual" {
            cx.page.overlays.borrow_mut().previous.insert(el, previous);
        }
        focus(cx, el, false);
        if shown(&cx.dom(), el) {
            schedule(cx, el, true, source);
        } else {
            // A focus listener synchronously hid the popover and queued a
            // close. Its toggle must precede this opening notification.
            event_loop::queue_task(cx.page, "popover toggle", move |cx| {
                if cx.dom().contains(el) {
                    send(
                        cx,
                        el,
                        "toggle",
                        false,
                        EventData::Toggle {
                            old: false,
                            new: true,
                            source,
                        },
                    );
                }
            });
        }
    }
    Ok(shown(&cx.dom(), el))
}

fn hide(cx: &mut Cx<'_>, el: NodeId, return_focus: bool, source: Option<NodeId>) {
    if !shown(&cx.dom(), el) || !cx.page.overlays.borrow_mut().closing.insert(el) {
        return;
    }
    if popover(&cx.dom(), el) != Some("manual") {
        let above: Vec<_> = cx
            .dom()
            .top_layer()
            .iter()
            .rev()
            .take_while(|&&(id, _)| id != el)
            .filter_map(|&(id, modal)| {
                (!modal && popover(&cx.dom(), id) != Some("manual")).then_some(id)
            })
            .collect();
        for id in above {
            hide(cx, id, false, None);
        }
    }
    before(cx, el, false, source);
    cx.page.overlays.borrow_mut().closing.remove(&el);
    if !shown(&cx.dom(), el) {
        return;
    }
    cx.dom_mut().set_layer(el, None);
    let previous = {
        let mut state = cx.page.overlays.borrow_mut();
        state.invokers.remove(&el);
        state.previous.remove(&el)
    };
    schedule(cx, el, false, source);
    if return_focus && let Some(previous) = previous {
        restore(cx, el, previous, false);
    }
}

// Keep the stack up to the closest ancestor of the element or its invoker.
// A hint does not displace an existing auto popover.
fn dismiss(cx: &mut Cx<'_>, el: NodeId, source: Option<NodeId>, hints_only: bool) {
    let mut close = Vec::new();
    {
        let dom = cx.dom();
        for &(id, modal) in dom.top_layer().iter().rev() {
            if modal || popover(&dom, id) == Some("manual") {
                continue;
            }
            if dom.shadow_contains(id, el) || source.is_some_and(|s| dom.shadow_contains(id, s)) {
                break;
            }
            if !hints_only || popover(&dom, id) == Some("hint") {
                close.push(id);
            }
        }
    }
    for id in close {
        hide(cx, id, false, None);
    }
}

pub(crate) fn changed(
    cx: &mut Cx<'_>,
    el: NodeId,
    attr: &str,
    old: Option<&str>,
    new: Option<&str>,
) {
    match attr {
        "open" if cx.dom().is_html_element(el, "details") && old.is_some() != new.is_some() => {
            schedule(cx, el, new.is_some(), None);
        }
        "open" if cx.dom().is_html_element(el, "dialog") => {
            if old.is_none() && new.is_some() {
                cx.page.overlays.borrow_mut().dialogs.push(el);
            } else if new.is_none() && old.is_some() {
                if cx.page.overlays.borrow().previous.contains_key(&el)
                    || cx.dom().top_layer().contains(&(el, true))
                {
                    finish_close(cx, el, None, None, true);
                } else {
                    cx.page.overlays.borrow_mut().dialogs.retain(|&id| id != el);
                }
                queue_focus_fixup(cx, el);
            }
        }
        "popover" if old.map(mode) != new.map(mode) && shown(&cx.dom(), el) => {
            hide(cx, el, true, None);
        }
        "commandfor" => {
            cx.page
                .overlays
                .borrow_mut()
                .targets
                .remove(&(el, "commandfor"));
        }
        "popovertarget" => {
            cx.page
                .overlays
                .borrow_mut()
                .targets
                .remove(&(el, "popovertarget"));
        }
        _ => {}
    }
}

pub(crate) fn disconnected(cx: &Cx<'_>, root: NodeId) {
    if cx.dom().top_layer().is_empty() && cx.page.overlays.borrow().dialogs.is_empty() {
        return;
    }
    let mut nodes = Vec::new();
    {
        let dom = cx.dom();
        let state = cx.page.overlays.borrow();
        for &(id, modal) in dom.top_layer() {
            let anchored = !modal
                && popover(&dom, id) != Some("manual")
                && state.invokers.get(&id).is_some_and(|&invoker| {
                    nodes
                        .iter()
                        .any(|&(parent, _)| dom.shadow_contains(parent, invoker))
                });
            if dom.shadow_contains(root, id) || anchored {
                nodes.push((id, modal));
            }
        }
    }
    let mut state = cx.page.overlays.borrow_mut();
    state
        .dialogs
        .retain(|&id| !cx.dom().shadow_contains(root, id));
    for (id, modal) in nodes {
        cx.dom_mut().set_layer(id, None);
        state.previous.remove(&id);
        state.invokers.remove(&id);
        if !modal {
            state.pending.remove(&id);
        }
    }
}

pub fn target(cx: &Cx<'_>, el: NodeId, attr: &'static str) -> Option<NodeId> {
    let dom = cx.dom();
    let root = dom.root_of(el);
    if let Some(&id) = cx.page.overlays.borrow().targets.get(&(el, attr)) {
        return (dom.contains(id) && dom.shadow_contains(dom.root_of(id), el)).then_some(id);
    }
    let key = dom.attr(el, attr).filter(|key| !key.is_empty())?;
    dom.descendants(root)
        .find(|&id| dom.attr(id, "id") == Some(key))
}

pub fn set_target(
    cx: &mut Cx<'_>,
    el: NodeId,
    attr: &'static str,
    value: Option<NodeId>,
) -> Fallible<()> {
    if let Some(id) = value {
        element::set_attr(cx, el, attr, String::new())?;
        cx.page.overlays.borrow_mut().targets.insert((el, attr), id);
    } else {
        element::remove_attr(cx, el, attr);
    }
    Ok(())
}

pub fn action(dom: &Dom, el: NodeId) -> &'static str {
    let raw = dom.attr(el, "popovertargetaction").unwrap_or_default();
    ["show", "hide"]
        .into_iter()
        .find(|key| raw.eq_ignore_ascii_case(key))
        .unwrap_or("toggle")
}

pub fn command(dom: &Dom, el: NodeId) -> String {
    let raw = dom.attr(el, "command").unwrap_or_default();
    if raw.starts_with("--") {
        return raw.into();
    }
    [
        "show-modal",
        "close",
        "request-close",
        "show-popover",
        "hide-popover",
        "toggle-popover",
    ]
    .into_iter()
    .find(|key| raw.eq_ignore_ascii_case(key))
    .unwrap_or("")
    .into()
}

pub(crate) fn activate(cx: &mut Cx<'_>, el: NodeId, clicked: NodeId) {
    let button = cx.dom().is_html_element(el, "button");
    let commandfor = button && cx.dom().attr(el, "commandfor").is_some();
    if commandfor {
        let Some(id) = target(cx, el, "commandfor") else {
            return;
        };
        let command = command(&cx.dom(), el);
        if command.is_empty() {
            return;
        }
        if !command.starts_with("--") {
            if command.ends_with("-popover") {
                if popover(&cx.dom(), id).is_none() {
                    return;
                }
            } else if !cx.dom().is_html_element(id, "dialog") {
                return;
            }
        }
        if !send(
            cx,
            id,
            "command",
            true,
            EventData::Command {
                command: command.clone(),
                source: el,
            },
        ) {
            return;
        }
        match command.as_str() {
            "show-modal" => {
                let _ = show(cx, id, true, Some(el));
            }
            "close" | "request-close" => {
                let value = cx.dom().attr(el, "value").map(str::to_string);
                close(cx, id, value, command == "request-close", Some(el));
            }
            "show-popover" | "hide-popover" | "toggle-popover" => {
                let force = (command != "toggle-popover").then_some(command == "show-popover");
                let _ = toggle(cx, id, force, Some(el));
            }
            _ => {}
        }
    } else if let Some(id) = target(cx, el, "popovertarget") {
        let dom = cx.dom();
        if !dom.element(id).is_some_and(|e| e.is_html())
            || (el != id && dom.shadow_contains(el, id) && dom.shadow_contains(id, clicked))
        {
            return;
        }
        let action = action(&dom, el);
        drop(dom);
        let force = (action != "toggle").then_some(action == "show");
        let _ = toggle(cx, id, force, Some(el));
    }
}

pub(crate) fn escape(cx: &mut Cx<'_>) {
    let top = cx
        .dom()
        .top_layer()
        .iter()
        .rev()
        .copied()
        .find(|&(id, modal)| modal || popover(&cx.dom(), id) != Some("manual"));
    if let Some((id, false)) = top {
        hide(cx, id, true, None);
        return;
    }
    let dialog = top
        .map(|(id, _)| id)
        .or_else(|| cx.page.overlays.borrow().dialogs.last().copied());
    if let Some(id) = dialog
        && closed_by(&cx.dom(), id) != "none"
    {
        close(cx, id, None, true, None);
    }
}

pub(crate) fn pointer_click(cx: &mut Cx<'_>, el: NodeId) {
    if cx.dom().top_layer().is_empty() && cx.page.overlays.borrow().dialogs.is_empty() {
        return;
    }
    let invoker = {
        let dom = cx.dom();
        std::iter::once(el)
            .chain(dom.ancestors(el))
            .find_map(|node| {
                target(cx, node, "popovertarget").or_else(|| target(cx, node, "commandfor"))
            })
    };
    dismiss(cx, el, invoker, false);
    let dialog = cx.page.overlays.borrow().dialogs.last().copied();
    if let Some(id) = dialog
        && closed_by(&cx.dom(), id) == "any"
        && !cx.dom().shadow_contains(id, el)
    {
        close(cx, id, None, true, None);
    }
}
