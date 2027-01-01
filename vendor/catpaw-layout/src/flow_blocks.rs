//! Edit a single list of ordinary in-flow blocks without constructing a
//! second tree. Taffy still places the siblings and collapses their margins.
//! A child keeps its layout only for an actual hit on its old constraints.

use super::{BoxId, BoxKind, BuildInput, LayoutTree, construct, inline::ShapedCache};
use catpaw_dom::{Change, Dom, NodeId, NodeKind};
use style::computed_values::position::T as Position;
use style::properties::ComputedValues;
use style::servo_arc::Arc;
use style::values::computed::{ContentVisibility, Perspective, ScrollSnapStrictness};
use style::values::specified::box_::{DisplayInside, DisplayOutside};

enum Child {
    Kept(BoxId),
    New(NodeId, Arc<ComputedValues>),
}

struct Edit {
    parent: BoxId,
    children: Vec<Child>,
    removed: Vec<BoxId>,
}

fn ordinary_element(dom: &Dom, node: NodeId) -> bool {
    dom.element(node).is_some_and(|el| {
        el.is_html()
            && el.shadow_root.is_none()
            && el.template_contents.is_none()
            && !matches!(
                &*el.name.local,
                "html"
                    | "body"
                    | "slot"
                    | "fieldset"
                    | "details"
                    | "summary"
                    | "ruby"
                    | "rtc"
                    | "rt"
                    | "rp"
            )
    })
}

/// New boxes must not require any of the document-wide passes skipped
/// by the live update (generated content, fragmentation, transforms, etc.).
fn new_block(
    input: &BuildInput<'_>,
    root: NodeId,
    previous: &[Child],
) -> Option<Arc<ComputedValues>> {
    let dom = input.dom;
    let mut root_style = None;
    for node in dom.traverse(root) {
        match dom.kind(node) {
            NodeKind::Text(_) | NodeKind::Comment(_) => continue,
            NodeKind::Element(_) => {}
            _ => return None,
        }
        let style = input.styles.plain_flow_style(node)?;
        if !ordinary_element(dom, node) || construct::is_replaced(dom, node) {
            return None;
        }
        // Shared computed values have identical flow constraints. The
        // per-node pseudo, element and replacement checks still apply.
        if node == root
            && previous
                .iter()
                .rev()
                .take(2)
                .any(|child| matches!(child, Child::New(_, prev) if Arc::ptr_eq(prev, &style)))
        {
            if dom
                .first_child(root)
                .is_none_or(|id| dom.last_child(root) == Some(id) && dom.node(id).is_text())
            {
                return Some(style);
            }
            root_style = Some(style);
            continue;
        }
        let display = style.clone_display();
        let block = display.outside() == DisplayOutside::Block;
        if display.is_list_item()
            || !matches!(
                display.inside(),
                DisplayInside::Flow | DisplayInside::FlowRoot
            )
            || !block
                && (node == root
                    || display.outside() != DisplayOutside::Inline
                    || display.inside() != DisplayInside::Flow)
            || !matches!(
                style.get_box().position,
                Position::Static | Position::Relative
            )
            || style.writing_mode.is_vertical()
            || style.get_box().float.is_floating()
            || style.get_column().is_multicol()
            || !style.clone_contain().is_empty()
            || !style.clone_container_type().is_empty()
            || style.clone_content_visibility() != ContentVisibility::Visible
            || super::containment::auto(style.clone_contain_intrinsic_width())
            || super::containment::auto(style.clone_contain_intrinsic_height())
            || !style.clone_text_box_trim().is_empty()
            || style.get_box().scroll_snap_type.strictness != ScrollSnapStrictness::None
            || style.clone_mix_blend_mode() != style::computed_values::mix_blend_mode::T::Normal
            || !matches!(style.clone_perspective(), Perspective::None)
            || super::query::transformed(&style)
        {
            return None;
        }
        if node == root {
            root_style = Some(style);
        }
    }
    root_style
}

impl LayoutTree {
    fn block_edit(
        &self,
        input: &BuildInput<'_>,
        changes: &[Change],
        restyled: &[NodeId],
    ) -> Option<Edit> {
        let dom = input.dom;
        let (parent, id) = changes.iter().find_map(|change| {
            let (Change::Inserted { parent, .. }
            | Change::Removed { parent, .. }
            | Change::Moved { parent, .. }) = *change
            else {
                return None;
            };
            let id = self.box_of(parent)?;
            (self.boxes[id].kind == BoxKind::Block
                && dom.contains(parent)
                && dom.is_connected(parent))
            .then_some((parent, id))
        })?;
        let container = &self.boxes[id];
        if self.needs_backdrop
            || !self.split_inlines.is_empty()
            || !self.perspective_parents.is_empty()
            || !dom.top_layer().is_empty()
            || !ordinary_element(dom, parent)
            || !Arc::ptr_eq(&container.style, &input.styles.plain_flow_style(parent)?)
        {
            return None;
        }
        // A framework often constructs new descendants while detached.
        // Their final subtree will be built in full. No other connected
        // edit may be hidden by a change to the container's child list.
        let in_new_child = |node| {
            let mut at = node;
            while let Some(p) = dom.parent(at) {
                if p == parent {
                    return !self.node_box.contains_key(at) && !self.inline_owner.contains_key(at);
                }
                at = p;
            }
            false
        };
        let mut checked = None;
        for change in changes {
            let target = match *change {
                Change::Inserted { parent: p, node }
                | Change::Removed { parent: p, node }
                | Change::Moved { parent: p, node }
                    if p == parent =>
                {
                    if dom.contains(node) && !dom.is_element(node)
                        || !dom.contains(node) && !self.node_box.contains_key(node)
                        || self.inline_owner.contains_key(node)
                    {
                        return None;
                    }
                    continue;
                }
                Change::Inserted { parent, .. }
                | Change::Removed { parent, .. }
                | Change::Moved { parent, .. } => parent,
                Change::Data(node) => node,
                Change::Freed(_) => continue,
            };
            if checked == Some(target) {
                continue;
            }
            checked = Some(target);
            if dom.contains(target) && dom.is_connected(target) && !in_new_child(target) {
                return None;
            }
        }
        for &node in restyled {
            if dom.contains(node) && dom.is_connected(node) && !in_new_child(node) {
                return None;
            }
        }
        self.validate_text_reflow(false)?;
        let mut removed = Vec::new();
        for &old in &container.children {
            let node = self.boxes[old].node?;
            if !dom.contains(node) || !dom.is_connected(node) {
                removed.push(old);
            } else if dom.parent(node) != Some(parent) {
                return None;
            }
        }
        let mut children = Vec::with_capacity(container.children.len());
        let mut whitespace = false;
        for node in dom.children(parent) {
            match dom.kind(node) {
                NodeKind::Comment(_) => continue,
                NodeKind::Text(text) if text.bytes().all(|b| b.is_ascii_whitespace()) => {
                    whitespace = true;
                    continue;
                }
                NodeKind::Element(_) => {}
                _ => return None,
            }
            if let Some(child) = self.box_of(node) {
                let b = &self.boxes[child];
                if b.parent != Some(id)
                    || !Arc::ptr_eq(&b.style, &input.styles.primary_style(node)?)
                {
                    return None;
                }
                children.push(Child::Kept(child));
            } else {
                children.push(Child::New(node, new_block(input, node, &children)?));
            }
        }
        // A whitespace-only container becomes an inline formatting context
        // when the last real block disappears.
        if whitespace && children.is_empty() {
            return None;
        }
        Some(Edit {
            parent: id,
            children,
            removed,
        })
    }

    pub(crate) fn update_block_children(
        &mut self,
        input: &BuildInput<'_>,
        changes: &[Change],
        restyled: &[NodeId],
    ) -> bool {
        let Some(Edit {
            parent,
            children,
            mut removed,
        }) = self.block_edit(input, changes, restyled)
        else {
            return false;
        };
        // Validation is complete. Newly allocated boxes may reuse the
        // indices of dead ones, so retire the old owner mappings first.
        self.reused = Default::default();
        self.fingerprints_current = false;
        let added = children
            .iter()
            .filter(|c| matches!(c, Child::New(..)))
            .count();
        let mut shaped = self
            .removed_text
            .take()
            .and_then(|(owner, cache)| (added > 0 && owner == parent).then_some(cache));
        if !removed.is_empty() && shaped.is_none() {
            // Only a removal-only edit retains the cache across turns.
            // Reserve once for the current batch on direct replacements.
            let limit = if added == 0 { 512 } else { 4096 };
            shaped = Some(Box::new(ShapedCache::with_capacity(
                removed.len().min(limit),
            )));
        }
        if !removed.is_empty() {
            while let Some(id) = removed.pop() {
                let b = self.boxes.remove(id).expect("live child");
                if let Some(node) = b.node {
                    self.node_box.remove(node);
                }
                if let (Some(cache), Some(text)) = (&mut shaped, b.inline) {
                    if added == 0 {
                        cache.remember(id, text);
                    } else {
                        cache.insert(id, text);
                    }
                }
                removed.extend(b.children);
            }
            self.inline_owner.retain(|node, id| {
                if self.boxes.contains_key(*id) {
                    return true;
                }
                self.inline_styles.remove(node);
                false
            });
        }
        for (id, b) in &mut self.boxes {
            b.transplanted = b.parent == Some(parent);
            if let Some(text) = &mut b.inline {
                text.reused_from = Some(id);
                text.kept_lines = text.line_inputs.is_some();
            }
        }
        self.boxes.reserve(added);
        let mut order = std::mem::take(&mut self.boxes[parent].children);
        order.clear();
        order.reserve(children.len());
        for child in children {
            order.push(match child {
                Child::Kept(id) => id,
                Child::New(node, style) => {
                    construct::append_block(self, input, parent, node, style, shaped.as_deref_mut())
                }
            });
        }
        if added == 0 {
            self.removed_text = shaped.map(|cache| (parent, cache));
        }
        self.boxes[parent].children = order;
        let mut next = Some(parent);
        while let Some(id) = next {
            let b = &mut self.boxes[id];
            b.cache.clear();
            next = b.parent;
        }
        // Promoted stacking descendants of equal z-index use document
        // order. Slot allocation order no longer reflects that order.
        let mut stack: Vec<_> = self.root.into_iter().collect();
        let mut rank = 0;
        while let Some(id) = stack.pop() {
            rank += 1;
            self.paint_ranks.insert(id, rank);
            stack.extend(self.boxes[id].children.iter().rev().copied());
        }
        super::tree::perform_layout(self);
        super::query::place(self);
        super::reuse::count_reused(self);
        true
    }
}
