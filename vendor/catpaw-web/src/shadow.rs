//! Shadow trees: `attachShadow()` and `ShadowRoot`.
//!
//! A shadow tree hangs off its host without being among its children; it
//! is connected when the host is, and events dispatched inside it reach
//! the host and beyond, retargeted (see `events`). Slots do not assign
//! anything yet, and styles are not scoped to shadow trees.

use catpaw_dom::{FragmentKind, NodeId, NodeKind};
use catpaw_js::{Exception, Fallible};

use crate::generated::{self as web, ShadowRootMode, SlotAssignmentMode};
use crate::page::Cx;
use crate::{Web, custom_elements, node};

/// <https://dom.spec.whatwg.org/#dom-element-attachshadow>
pub(crate) fn attach(cx: &mut Cx<'_>, host: NodeId, init: web::ShadowRootInit) -> Fallible<NodeId> {
    node::check(cx, host)?;
    {
        let dom = cx.dom();
        let Some(data) = dom.element(host) else {
            return Err(Exception::not_supported(
                "Only elements can host a shadow tree",
            ));
        };
        if !catpaw_dom::html::accepts_shadow_root(data)
            || custom_elements::shadow_disabled(cx.page, &dom, host)
        {
            return Err(Exception::not_supported(
                "Element cannot host a shadow tree",
            ));
        }
        if let Some(root) = data.shadow_root {
            if let NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
                declarative: true,
                open,
                ..
            }) = dom.kind(root)
                && *open == (init.mode == ShadowRootMode::Open)
            {
                drop(dom);
                if let NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
                    declarative, ..
                }) = &mut cx.dom_mut().node_mut(root).kind
                {
                    *declarative = false;
                }
                node::replace_all(cx, None, root);
                return Ok(root);
            }
            return Err(Exception::not_supported(
                "The element already hosts a shadow tree",
            ));
        }
    }
    let document = cx.dom().owner_document(host);
    let registry = custom_elements::from_options(cx, document, init.custom_element_registry)?;
    let kind = FragmentKind::ShadowRoot {
        host,
        open: init.mode == ShadowRootMode::Open,
        delegates_focus: init.delegates_focus,
        clonable: init.clonable,
        serializable: init.serializable,
        declarative: false,
        manual: init.slot_assignment == SlotAssignmentMode::Manual,
        defer_registry: init.custom_element_registry == Some(None),
    };
    let mut dom = cx.dom_mut();
    let shadow = dom.create_fragment(kind);
    custom_elements::remember(cx.page, shadow, registry);
    dom.adopt_subtree(shadow, document);
    if let Some(data) = dom.element_mut(host) {
        data.shadow_root = Some(shadow);
    }
    Ok(shadow)
}

/// What a shadow root was attached with.
struct Facts {
    host: NodeId,
    open: bool,
    delegates_focus: bool,
    clonable: bool,
    serializable: bool,
    manual: bool,
}

fn facts(cx: &Cx<'_>, this: NodeId) -> Fallible<Facts> {
    node::check(cx, this)?;
    match cx.dom().kind(this) {
        NodeKind::DocumentFragment(FragmentKind::ShadowRoot {
            host,
            open,
            delegates_focus,
            clonable,
            serializable,
            manual,
            ..
        }) => Ok(Facts {
            host: *host,
            open: *open,
            delegates_focus: *delegates_focus,
            clonable: *clonable,
            serializable: *serializable,
            manual: *manual,
        }),
        _ => Err(Exception::type_error("The node is not a shadow root")),
    }
}

impl web::ShadowRootImpl for Web {
    fn mode(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ShadowRootMode> {
        Ok(if facts(cx, this)?.open {
            ShadowRootMode::Open
        } else {
            ShadowRootMode::Closed
        })
    }

    fn delegates_focus(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        Ok(facts(cx, this)?.delegates_focus)
    }

    fn serializable(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        Ok(facts(cx, this)?.serializable)
    }

    fn slot_assignment(cx: &mut Cx<'_>, this: NodeId) -> Fallible<SlotAssignmentMode> {
        Ok(if facts(cx, this)?.manual {
            SlotAssignmentMode::Manual
        } else {
            SlotAssignmentMode::Named
        })
    }

    fn clonable(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        Ok(facts(cx, this)?.clonable)
    }

    fn host(cx: &mut Cx<'_>, this: NodeId) -> Fallible<NodeId> {
        Ok(facts(cx, this)?.host)
    }

    fn inner_html(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        facts(cx, this)?;
        Ok(catpaw_dom::to_html(&cx.dom(), this, true))
    }

    fn set_inner_html(cx: &mut Cx<'_>, this: NodeId, value: String) -> Fallible<()> {
        let host = facts(cx, this)?.host;
        let fragment = crate::element::parse_with_registry(cx, &value, host, this);
        node::replace_all(cx, Some(fragment), this);
        Ok(())
    }
}

/// <https://dom.spec.whatwg.org/#find-flattened-slottables>: the nodes a
/// slot shows, with nested slots replaced by what they show, and the
/// slot's own children when nothing is assigned.
fn flattened(dom: &catpaw_dom::Dom, slot: NodeId) -> Vec<NodeId> {
    let mut assigned = dom.assigned_nodes(slot);
    if assigned.is_empty() {
        assigned = dom.children(slot).collect();
    }
    let mut out = Vec::new();
    for node in assigned {
        let is_slot = dom
            .element(node)
            .is_some_and(|el| el.is_html() && &*el.name.local == "slot");
        if is_slot {
            out.extend(flattened(dom, node));
        } else {
            out.push(node);
        }
    }
    out
}

impl web::HTMLSlotElementImpl for Web {
    fn assigned_nodes(
        cx: &mut Cx<'_>,
        this: NodeId,
        options: web::AssignedNodesOptions,
    ) -> Fallible<Vec<NodeId>> {
        node::check(cx, this)?;
        let dom = cx.dom();
        Ok(if options.flatten {
            flattened(&dom, this)
        } else {
            dom.assigned_nodes(this)
        })
    }

    fn assigned_elements(
        cx: &mut Cx<'_>,
        this: NodeId,
        options: web::AssignedNodesOptions,
    ) -> Fallible<Vec<NodeId>> {
        let nodes = Self::assigned_nodes(cx, this, options)?;
        let dom = cx.dom();
        Ok(nodes.into_iter().filter(|&n| dom.is_element(n)).collect())
    }
}

impl web::SlottableImpl for Web {
    fn assigned_slot(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<NodeId>> {
        node::check(cx, this)?;
        // A closed shadow tree keeps its slots to itself.
        let dom = cx.dom();
        let Some(slot) = dom.assigned_slot(this) else {
            return Ok(None);
        };
        let open = matches!(
            dom.kind(dom.root_of(slot)),
            NodeKind::DocumentFragment(FragmentKind::ShadowRoot { open: true, .. })
        );
        Ok(open.then_some(slot))
    }
}

impl Web {
    /// Associate a filtered fragment (including its declarative roots)
    /// with the host's scoped registry before queuing any upgrades.
    pub fn prepare_html_fragment(cx: &mut Cx<'_>, fragment: NodeId, context: NodeId) {
        custom_elements::associate_fragment(cx.page, fragment, context);
        custom_elements::subtree_created(cx.page, fragment);
    }
}
