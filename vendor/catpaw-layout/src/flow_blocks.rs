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
    local: bool,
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
        let (_, local) = self.validate_text_reflow(true)?;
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
            local,
        })
    }

    /// When a whole run of text leaves is replaced, the previous boxes
    /// already describe their positions in the parent. Keep them only if
    /// every slot had the same constraints and complete layout output,
    /// including overflow, baselines and margin collapse. No intrinsic
    /// measurements may depend on the old strings (checked by the caller).
    fn replace_text_blocks(
        &mut self,
        input: &BuildInput<'_>,
        parent: BoxId,
        children: &[Child],
        removed: &[BoxId],
    ) -> Option<()> {
        use crate::inline::{InlineContext, InlineItem, SimpleStyles, brush_for};

        if children.is_empty()
            || removed.len() != children.len()
            || self.boxes[parent].children.len() != children.len()
        {
            return None;
        }
        let dom = input.dom;
        let first = &self.boxes[removed[0]];
        let reference = first.style.clone();
        let constraints = first.inline.as_ref()?.flow_input?;
        let output = self.boxes[removed[0]].cache.get(&constraints)?;
        let mut equivalent = [None; 4];
        let mut cursor = 0;
        let mut slots = Vec::with_capacity(children.len());
        let mut by_text =
            rustc_hash::FxHashMap::with_capacity_and_hasher(children.len(), Default::default());
        for (&id, child) in removed.iter().zip(children) {
            let Child::New(node, style) = child else {
                return None;
            };
            let text = dom.first_child(*node)?;
            if dom.last_child(*node) != Some(text) {
                return None;
            }
            let data = dom.node(text).as_text()?;
            if data.is_empty() || !data.is_ascii() || data.trim() != data {
                return None;
            }
            by_text
                .entry(data)
                .and_modify(|i| *i = None)
                .or_insert(Some(slots.len()));
            let b = &mut self.boxes[id];
            let ctx = b.inline.as_ref()?;
            if b.kind != BoxKind::InlineRoot
                || !b.children.is_empty()
                || ctx.line_inputs.is_none()
                || ctx.flow_input != Some(constraints)
                || b.cache.get(&constraints) != Some(output)
                || self.inline_owner.get(ctx.direct_text_node()?) != Some(&id)
            {
                return None;
            }
            // All Arcs remain live throughout validation. Compare each
            // shared style once, including the styles from the last pass.
            for candidate in [&b.style, style] {
                let key = candidate.heap_ptr() as usize;
                if !Arc::ptr_eq(&reference, candidate) && !equivalent.contains(&Some(key)) {
                    if reference.compatible_box_update(candidate) != Some(false) {
                        return None;
                    }
                    equivalent[cursor] = Some(key);
                    cursor = (cursor + 1) % equivalent.len();
                }
            }
            slots.push((b.layout, b.origin, text, data, None));
        }

        // Only move the small placement records. Leave Parley layouts in
        // their boxes. A slot and its source are both consumed at most once.
        self.removed_text = None;
        self.previous_heights = None;
        self.inline_owner.retain(|node, id| {
            if self.boxes[*id].parent != Some(parent) {
                return true;
            }
            self.inline_styles.remove(node);
            false
        });
        let mut spare = Vec::new();
        for &id in removed {
            let b = &self.boxes[id];
            self.node_box.remove(b.node.unwrap());
            let old = b.inline.as_ref().unwrap().source_text();
            if let Some(i) = by_text.get_mut(old).and_then(Option::take) {
                slots[i].4 = Some(id);
            } else {
                spare.push(id);
            }
        }
        let mut styles = SimpleStyles::default();
        let mut local = true;
        for (i, (layout, origin, text, data, source)) in slots.into_iter().enumerate() {
            let Child::New(node, style) = &children[i] else {
                unreachable!()
            };
            let id = source.unwrap_or_else(|| spare.pop().unwrap());
            self.boxes[parent].children[i] = id;
            let b = &mut self.boxes[id];
            b.layout = layout;
            b.origin = origin;
            b.node = Some(*node);
            b.style = style.clone();
            b.transplanted = false;
            self.node_box.insert(*node, id);
            self.inline_owner.insert(text, id);
            let ctx = b.inline.as_mut().unwrap();
            if source.is_some()
                && ctx.rebind_text(&mut styles, data, style, brush_for(*node), brush_for(text))
            {
                ctx.reused_from = Some(id);
                ctx.kept_lines = true;
                self.inline_styles.insert(text, style.clone());
                self.reused.kept_records += 1;
            } else {
                let ctx = InlineContext::build(
                    self,
                    dom,
                    input.styles,
                    id,
                    [InlineItem::Text(text)],
                    None,
                );
                self.boxes[id].inline = Some(ctx);
                local = self.reflow_text_leaf(id, constraints) && local;
            }
        }
        self.refresh_paint_ranks();
        // Any new wrapping or changed overflow invalidates the whole
        // ancestor chain. Unchanged leaf caches are still valid for a
        // subsequent request with exactly matching constraints.
        if !local {
            let mut next = Some(parent);
            while let Some(id) = next {
                let b = &mut self.boxes[id];
                b.cache.clear();
                next = b.parent;
            }
            super::tree::perform_layout(self);
            super::query::place(self);
        }
        super::reuse::count_reused(self);
        if local {
            self.reused.laid_out = self.boxes.len() - (children.len() - self.reused.kept_records);
        }
        Some(())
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
            local,
        }) = self.block_edit(input, changes, restyled)
        else {
            return false;
        };
        // Validation is complete. Newly allocated boxes may reuse the
        // indices of dead ones, so retire the old owner mappings first.
        self.reused = Default::default();
        self.fingerprints_current = false;
        if local
            && self
                .replace_text_blocks(input, parent, &children, &removed)
                .is_some()
        {
            return true;
        }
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
        self.refresh_paint_ranks();
        super::tree::perform_layout(self);
        super::query::place(self);
        super::reuse::count_reused(self);
        true
    }

    fn refresh_paint_ranks(&mut self) {
        // Promoted stacking descendants of equal z-index use document
        // order. Slot allocation order no longer reflects that order.
        let mut stack: Vec<_> = self.root.into_iter().collect();
        let mut rank = 0;
        while let Some(id) = stack.pop() {
            rank += 1;
            self.paint_ranks.insert(id, rank);
            stack.extend(self.boxes[id].children.iter().rev().copied());
        }
    }
}
