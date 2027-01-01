//! A text edit need not discard every existing block and inline context.
//! Validate the entire change set first. If any invariant fails the caller
//! builds a new box tree with the usual shaping and subtree caches.

use super::{BoxKind, BuildInput, ContainmentState, LayoutTree, Positioning, Reused};
use crate::inline::{InlineContext, InlineItem};
use catpaw_dom::{Change, NodeId, NodeKind};
use std::collections::HashSet;
use style::servo_arc::Arc;
use style::values::specified::box_::DisplayInside;

/// One previous layout for toggles between two sets of definite leaf
/// heights. The normal style, DOM and layout validation still runs on
/// every change. Never infer positions, overflow or collapsed margins.
pub(super) struct HeightLayout {
    version: u64,
    changes: Vec<(super::BoxId, f32, f32)>,
    boxes: Vec<(super::BoxId, taffy::Layout)>,
}

fn height_change(
    b: &super::LayoutBox,
    next: &style::properties::ComputedValues,
) -> Option<(f32, f32)> {
    use style::values::computed::Size;
    let before = b.style.get_position();
    let after = next.get_position();
    if b.kind != BoxKind::InlineRoot
        || !b.children.is_empty()
        || before.width != after.width
        || before.min_width != after.min_width
        || before.max_width != after.max_width
        || before.min_height != after.min_height
        || before.max_height != after.max_height
    {
        return None;
    }
    let (Size::LengthPercentage(a), Size::LengthPercentage(b)) = (&before.height, &after.height)
    else {
        return None;
    };
    Some((a.0.to_length()?.px(), b.0.to_length()?.px()))
}

impl LayoutTree {
    /// Keep block identities for text edits and changes to a block's
    /// child list. The page checks stylesheet and scroll generations
    /// before attempting an update.
    pub fn update_flow_text(
        &mut self,
        input: &BuildInput<'_>,
        state: &ContainmentState,
        since: u64,
        restyled: &[NodeId],
    ) -> bool {
        if self.viewport != input.viewport
            || self.window_scroll != input.window_scroll
            || self.scroll_offsets != *input.scroll_offsets
            || &self.containment != state
            || !std::sync::Arc::ptr_eq(&self.fonts, input.fonts)
            || !self.top_layer.is_empty()
            || !self.oof_root.is_empty()
            || !self.transformed_branches.is_empty()
            || !self.column_fragments.is_empty()
            || !self.snap_containers.is_empty()
            || self.has_text_trim
            || !self.generated.is_empty()
            || !self.first_letters.is_empty()
            || !self.ruby.is_empty()
            || !self.graphics.is_empty()
            || !self.clip_text.is_empty()
            || !self.skipping.is_empty()
            || !self.auto_candidates.is_empty()
            || !self.size_candidates.is_empty()
            || input.styles.has_size_containers()
        {
            return false;
        }
        let dom = input.dom;
        let Some(changes) = dom.changes_since(since) else {
            return false;
        };
        if changes.is_empty() {
            return false;
        }
        // Pure attribute updates belong to update_box_styles. In
        // particular, avoid building two sets of candidate text owners
        // for every CSSOM write.
        if !restyled.is_empty()
            && changes
                .iter()
                .all(|c| matches!(*c, Change::Data(n) if dom.contains(n) && dom.is_element(n)))
        {
            return false;
        }
        self.update_direct_text(input, changes, restyled)
            || self.update_nested_text(input, changes, restyled)
            || self.update_block_children(input, changes, restyled)
    }

    fn update_direct_text(
        &mut self,
        input: &BuildInput<'_>,
        changes: &[Change],
        restyled: &[NodeId],
    ) -> bool {
        let dom = input.dom;
        let mut affected = HashSet::new();
        for change in changes {
            let parent = match *change {
                Change::Inserted { parent, node } | Change::Removed { parent, node } => {
                    if !dom.contains(parent) || !dom.is_connected(parent) {
                        continue;
                    }
                    if !dom.contains(node) || !matches!(dom.kind(node), NodeKind::Text(_)) {
                        return false;
                    }
                    parent
                }
                Change::Moved { parent, .. } => {
                    if !dom.contains(parent) || !dom.is_connected(parent) {
                        continue;
                    }
                    return false;
                }
                Change::Data(node) => {
                    if !dom.contains(node) || !dom.is_connected(node) {
                        continue;
                    }
                    match dom.kind(node) {
                        NodeKind::Text(_) => {
                            let Some(parent) = dom.parent(node) else {
                                return false;
                            };
                            parent
                        }
                        NodeKind::Element(_) => node,
                        _ => return false,
                    }
                }
                Change::Freed(_) => continue,
            };
            // A newly inserted subtree has no prior inline context to patch.
            if !self.node_box.contains_key(parent) {
                return false;
            }
            affected.insert(parent);
        }
        if affected.is_empty()
            || affected.len() >= self.boxes.len()
            || restyled.iter().any(|node| !affected.contains(node))
        {
            return false;
        }
        let mut replacements = Vec::with_capacity(affected.len());
        for element in affected {
            let Some(el) = dom.element(element) else {
                return false;
            };
            if !el.is_html()
                || el.shadow_root.is_some()
                || el.template_contents.is_some()
                || !dom.is_connected(element)
            {
                return false;
            }
            let Some(&id) = self.node_box.get(element) else {
                return false;
            };
            let b = &self.boxes[id];
            let Some(context) = &b.inline else {
                return false;
            };
            let Some(old) = context.direct_text_node() else {
                return false;
            };
            let Some(new) = dom.first_child(element) else {
                return false;
            };
            if dom.last_child(element) != Some(new)
                || !dom
                    .node(new)
                    .as_text()
                    .is_some_and(|s| s.chars().any(|c| !c.is_whitespace()))
                || !b.children.is_empty()
                || self.inline_owner.get(old) != Some(&id)
                || !input
                    .styles
                    .plain_flow_style(element)
                    .is_some_and(|v| Arc::ptr_eq(&v, &b.style))
            {
                return false;
            }
            replacements.push((id, old, new, context.flow_input));
        }
        let Some((mut reused, mut local)) =
            self.validate_text_reflow(replacements.iter().all(|item| item.3.is_some()))
        else {
            return false;
        };
        // Remove all old keys before adding the new ones. Moving two text
        // nodes in the same update must not erase an already rebound key.
        for &(id, old, _, _) in &replacements {
            self.inline_owner.remove(old);
            self.inline_styles.remove(old);
            if self.boxes[id]
                .inline
                .take()
                .is_some_and(|text| text.line_inputs.is_some())
            {
                reused.kept_lines -= 1;
            }
            reused.shaped -= 1;
            reused.reshaped += 1;
        }
        for &(id, _, new, previous) in &replacements {
            self.inline_owner.insert(new, id);
            let context = InlineContext::build(
                self,
                dom,
                input.styles,
                id,
                vec![InlineItem::Text(new)],
                None,
            );
            self.boxes[id].inline = Some(context);
            if local && let Some(constraints) = previous {
                local = self.reflow_text_leaf(id, constraints);
            }
        }
        self.finish_text_reflow(replacements.into_iter().map(|r| r.0), reused, local);
        true
    }

    pub(crate) fn validate_text_reflow(&self, mut local: bool) -> Option<(Reused, bool)> {
        // The block layouter may consult neighboring floats, column
        // offsets or adjusted physical axes. Do not retain those states.
        let mut reused = Reused::default();
        for b in self.boxes.values() {
            if !matches!(b.kind, BoxKind::Block | BoxKind::InlineRoot)
                || !matches!(
                    b.style.clone_display().inside(),
                    DisplayInside::Flow | DisplayInside::FlowRoot
                )
                || !matches!(b.positioning, Positioning::Static | Positioning::Relative)
                || b.style.writing_mode.is_vertical()
                || b.style.get_box().float.is_floating()
                || b.style.get_column().is_multicol()
                || b.has_legend
                || !b.style.clone_contain().is_empty()
                || crate::anchor_position::has_references(b)
            {
                return None;
            }
            if local && b.cache.has_measurements() {
                local = false;
            }
            if let Some(text) = &b.inline {
                if !text.boxes.is_empty() {
                    return None;
                }
                reused.shaped += 1;
                reused.kept_lines += usize::from(text.line_inputs.is_some());
            }
        }
        Some((reused, local))
    }

    pub(crate) fn finish_text_reflow(
        &mut self,
        changed: impl ExactSizeIterator<Item = crate::BoxId>,
        mut reused: Reused,
        local: bool,
    ) {
        self.fingerprints_current = false;
        if local {
            reused.laid_out = self.boxes.len() - changed.len();
            self.reused = reused;
            return;
        }
        // If any output changed, invalidate all paths together, including
        // earlier leaves which were tentatively measured in this batch.
        for id in changed {
            let mut at = Some(id);
            while let Some(current) = at {
                let b = &mut self.boxes[current];
                b.transplanted = false;
                b.cache.clear();
                at = b.parent;
            }
        }
        crate::tree::perform_layout(self);
        crate::query::place(self);
        self.reused = reused;
    }

    /// Resize existing plain flow boxes or repaint a changed background
    /// without recompiling the box hierarchy. No mutation is applied until
    /// all affected style comparisons and structural checks have succeeded.
    pub fn update_box_styles(
        &mut self,
        input: &BuildInput<'_>,
        state: &ContainmentState,
        since: u64,
        restyled: &[NodeId],
    ) -> bool {
        if restyled.is_empty()
            || self.viewport != input.viewport
            || self.window_scroll != input.window_scroll
            || self.scroll_offsets != *input.scroll_offsets
            || &self.containment != state
            || !std::sync::Arc::ptr_eq(&self.fonts, input.fonts)
            || !self.top_layer.is_empty()
            || self.generated.has_pseudos()
            || !self.transformed_branches.is_empty()
            || !self.column_fragments.is_empty()
            || !self.snap_containers.is_empty()
            || self.has_text_trim
            || self.needs_backdrop
            || !self.first_letters.is_empty()
            || !self.ruby.is_empty()
            || !self.graphics.is_empty()
            || !self.clip_text.is_empty()
            || !self.skipping.is_empty()
            || !self.auto_candidates.is_empty()
            || !self.size_candidates.is_empty()
            || input.styles.has_size_containers()
        {
            return false;
        }
        let dom = input.dom;
        let Some(changes) = dom.changes_since(since) else {
            return false;
        };
        if changes.is_empty() {
            return false;
        }
        let mut nodes = restyled.to_vec();
        for change in changes {
            match *change {
                Change::Data(node) => {
                    if !dom.contains(node) || !dom.is_connected(node) {
                        continue;
                    }
                    nodes.push(node);
                }
                Change::Inserted { parent, .. }
                | Change::Removed { parent, .. }
                | Change::Moved { parent, .. } => {
                    if !dom.contains(parent) || !dom.is_connected(parent) {
                        continue;
                    }
                    return false;
                }
                Change::Freed(_) => continue,
            }
        }
        nodes.sort_unstable();
        nodes.dedup();
        let mut updates = Vec::with_capacity(nodes.len());
        // Siblings often share both old and new computed values. Keep
        // the last few compatibility checks for this validation only.
        // Every old Arc stays in self.boxes and every new Arc in updates
        // until this loop ends. These addresses cannot be recycled here.
        let mut compared = [None; 4];
        let mut cursor = 0;
        let mut geometry = false;
        // Bound the extra storage, and only snapshot broad restyles.
        let mut heights = (self.boxes.len() <= 4096 && nodes.len() >= 32)
            .then(|| Vec::with_capacity(nodes.len()));
        for node in nodes {
            if !dom.contains(node) {
                return false;
            }
            let Some(&id) = self.node_box.get(node) else {
                return false;
            };
            let Some(element) = dom.element(node) else {
                return false;
            };
            if !element.is_html()
                || element.shadow_root.is_some()
                || element.template_contents.is_some()
                // Only these elements and list items (checked below)
                // supply HTML numbering inputs to existing markers.
                || matches!(&*element.name.local, "ol" | "ul" | "menu")
                || !dom.is_connected(node)
            {
                return false;
            }
            let Some(style) = input.styles.plain_flow_style(node) else {
                return false;
            };
            let b = &self.boxes[id];
            if !matches!(b.kind, BoxKind::Block | BoxKind::InlineRoot)
                || !matches!(
                    style.clone_display().inside(),
                    DisplayInside::Flow | DisplayInside::FlowRoot
                )
                || style.clone_display().is_list_item()
            {
                return false;
            }
            if !Arc::ptr_eq(&b.style, &style) {
                let pair = (b.style.heap_ptr() as usize, style.heap_ptr() as usize);
                let resize = if let Some(&(_, resize)) =
                    compared.iter().flatten().find(|(key, _)| *key == pair)
                {
                    resize
                } else {
                    let Some(resize) = b.style.compatible_box_update(&style) else {
                        return false;
                    };
                    compared[cursor] = Some((pair, resize));
                    cursor = (cursor + 1) % compared.len();
                    resize
                };
                geometry |= resize;
                if resize && let Some(changes) = &mut heights {
                    if let Some((old, new)) = height_change(b, &style) {
                        changes.push((id, old, new));
                    } else {
                        heights = None;
                    }
                }
                updates.push((id, style));
            }
        }
        if updates.is_empty() {
            return false;
        }
        // An empty block cannot change the constraints inside an
        // unrelated atomic inline (e.g. a button). Restrict this exception
        // to direct children of ordinary block containers.
        let empty_blocks = updates.iter().all(|(id, _)| {
            let b = &self.boxes[*id];
            b.kind == BoxKind::Block
                && b.children.is_empty()
                && b.parent
                    .is_some_and(|p| self.boxes[p].kind == BoxKind::Block)
        });
        if geometry
            && (!self.oof_root.is_empty()
                || self.boxes.values().any(|b| {
                    !matches!(b.kind, BoxKind::Block | BoxKind::InlineRoot)
                        || !matches!(
                            b.style.clone_display().inside(),
                            DisplayInside::Flow | DisplayInside::FlowRoot
                        )
                        || !matches!(b.positioning, Positioning::Static | Positioning::Relative)
                        || b.style.writing_mode.is_vertical()
                        || b.style.get_box().float.is_floating()
                        || b.style.get_column().is_multicol()
                        || b.has_legend
                        || !empty_blocks && b.inline.as_ref().is_some_and(|ic| !ic.boxes.is_empty())
                        || !b.style.clone_contain().is_empty()
                        || crate::anchor_position::has_references(b)
                }))
        {
            return false;
        }
        // All styles are compatible except for the dimensions checked
        // above and background color. Require exactly the inverse set of
        // height changes on the same boxes and consecutive DOM revisions.
        let previous = self.previous_heights.take();
        let mut restored = false;
        if let Some(changes) = heights.filter(|c| c.len() >= 32) {
            let mut boxes = previous
                .filter(|last| {
                    last.version == since
                        && last.changes.len() == changes.len()
                        && last
                            .changes
                            .iter()
                            .zip(&changes)
                            .all(|(&(id, a, b), &change)| change == (id, b, a))
                        && last.boxes.len() == self.boxes.len()
                        && last.boxes.iter().map(|&(id, _)| id).eq(self.boxes.keys())
                })
                .map(|last| last.boxes);
            if let Some(saved) = &mut boxes {
                for ((_, geometry), b) in saved.iter_mut().zip(self.boxes.values_mut()) {
                    std::mem::swap(geometry, &mut b.layout);
                    b.transplanted = false;
                    b.cache.clear();
                    if let Some(text) = &mut b.inline {
                        text.flow_input = None;
                    }
                }
                restored = true;
            }
            self.previous_heights = Some(Box::new(HeightLayout {
                version: dom.version(),
                changes,
                boxes: boxes
                    .unwrap_or_else(|| self.boxes.iter().map(|(id, b)| (id, b.layout)).collect()),
            }));
        }
        let mut cleared_parent = None;
        for (id, style) in updates {
            let b = &mut self.boxes[id];
            let previous = std::mem::replace(&mut b.style, style);
            if geometry && !restored {
                b.transplanted = false;
                b.update_size_cache(&previous);
                // No layout runs between these assignments. A second
                // sibling cannot have repopulated any ancestor cache.
                let mut next = b.parent;
                if next == cleared_parent {
                    continue;
                }
                cleared_parent = next;
                while let Some(key) = next {
                    let b = &mut self.boxes[key];
                    b.transplanted = false;
                    b.cache.clear();
                    next = b.parent;
                }
            }
        }
        let mut reused = Reused::default();
        for b in self.boxes.values_mut() {
            if let Some(text) = &mut b.inline {
                reused.shaped += 1;
                text.kept_lines = text.line_inputs.is_some();
            }
        }
        self.fingerprints_current = false;
        if geometry {
            if restored {
                reused.laid_out = self.boxes.len();
            } else {
                crate::tree::perform_layout(self);
            }
            crate::query::place(self);
        } else {
            reused.laid_out = self.boxes.len();
        }
        reused.kept_lines = self
            .boxes
            .values()
            .filter(|b| b.inline.as_ref().is_some_and(|i| i.kept_lines))
            .count();
        // A change in wrapping, line metrics or text placement prevents
        // geometry-only reuse, even when both heights were definite.
        if reused.kept_lines != reused.shaped {
            self.previous_heights = None;
        }
        self.reused = reused;
        true
    }
}
