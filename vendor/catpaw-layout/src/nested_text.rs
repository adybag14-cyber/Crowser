//! Mixed text edits in plain inline formatting contexts. Rebuild the
//! affected inline items with their current styles and stable box owners.
//! Structural changes, replaced content and uncertain style changes go
//! back to ordinary construction before any layout records are modified.
use super::{BoxId, BoxKind, BuildInput, LayoutTree};
use crate::inline::{InlineContext, InlineItem};
use catpaw_dom::{Change, NodeId, NodeKind};
use std::collections::HashSet;
use style::properties::ComputedValues;
use style::servo_arc::Arc;
use style::values::specified::box_::{DisplayInside, DisplayOutside};

struct Replacement {
    id: BoxId,
    style: Arc<ComputedValues>,
    children: Vec<InlineItem>,
    owners: Vec<NodeId>,
    constraints: Option<taffy::LayoutInput>,
}

struct Collect<'a, 'b> {
    tree: &'a LayoutTree,
    input: &'a BuildInput<'b>,
    id: BoxId,
    inserted: &'a HashSet<NodeId>,
    owners: Vec<NodeId>,
    visible: bool,
}

fn same_layout(a: &Arc<ComputedValues>, b: &Arc<ComputedValues>) -> bool {
    Arc::ptr_eq(a, b) || a.compatible_box_update(b) == Some(false)
}

impl Collect<'_, '_> {
    fn children(&mut self, parent: NodeId, depth: usize) -> Option<Vec<InlineItem>> {
        if depth > 48 {
            return None;
        }
        let dom = self.input.dom;
        let mut items = Vec::new();
        for child in dom.children(parent) {
            match dom.kind(child) {
                NodeKind::Text(text) => {
                    if !self.inserted.contains(&child)
                        && self.tree.inline_owner.get(child) != Some(&self.id)
                    {
                        return None;
                    }
                    self.visible |= text.chars().any(|c| !c.is_whitespace());
                    self.owners.push(child);
                    items.push(InlineItem::Text(child))
                }
                NodeKind::Comment(_) => {}
                NodeKind::Element(el) => {
                    if self.tree.inline_owner.get(child) != Some(&self.id)
                        || self.tree.split_inlines.contains_key(&child)
                        || !el.is_html()
                        || el.shadow_root.is_some()
                        || el.template_contents.is_some()
                        || matches!(
                            &*el.name.local,
                            "slot" | "ruby" | "rt" | "rp" | "br" | "wbr" | "details" | "summary"
                        )
                        || crate::construct::is_replaced(dom, child)
                    {
                        return None;
                    }
                    let style = self.input.styles.plain_flow_style(child)?;
                    let old = self.tree.inline_styles.get(child)?;
                    let display = style.clone_display();
                    if !same_layout(old, &style)
                        || display.outside() != DisplayOutside::Inline
                        || display.inside() != DisplayInside::Flow
                        || display.is_list_item()
                        || style.get_box().float.is_floating()
                        || style.writing_mode.is_vertical()
                    {
                        return None;
                    }
                    self.owners.push(child);
                    let children = self.children(child, depth + 1)?;
                    items.push(InlineItem::Element {
                        node: child,
                        style,
                        children,
                        first: true,
                        last: true,
                    });
                }
                _ => return None,
            }
        }
        Some(items)
    }
}

impl LayoutTree {
    /// Called only after the shared flow-update guard has ruled out
    /// viewport, font, scroll, generated-content and containment changes.
    pub(crate) fn update_nested_text(
        &mut self,
        input: &BuildInput<'_>,
        changes: &[Change],
        restyled: &[NodeId],
    ) -> bool {
        if !self.split_inlines.is_empty() || self.needs_backdrop {
            return false;
        }
        let dom = input.dom;
        let mut roots = HashSet::new();
        let mut inserted = HashSet::new();
        let mut removed = Vec::new();
        let mut text_change = false;
        let owner = |n: NodeId| {
            self.inline_owner
                .get(n)
                .or_else(|| self.node_box.get(n))
                .copied()
        };
        for change in changes {
            let parent = match *change {
                Change::Inserted { parent, node } => {
                    if !dom.contains(parent) || !dom.is_connected(parent) {
                        continue;
                    }
                    if !dom.contains(node) || !matches!(dom.kind(node), NodeKind::Text(_)) {
                        return false;
                    }
                    text_change = true;
                    inserted.insert(node);
                    parent
                }
                Change::Removed { parent, node } => {
                    if !dom.contains(parent) || !dom.is_connected(parent) {
                        continue;
                    }
                    if !dom.contains(node) || !matches!(dom.kind(node), NodeKind::Text(_)) {
                        return false;
                    }
                    if !inserted.contains(&node)
                        && self.inline_owner.get(node).copied() != owner(parent)
                    {
                        return false;
                    }
                    text_change = true;
                    removed.push(node);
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
                        NodeKind::Element(_) => node,
                        NodeKind::Text(_) => {
                            text_change = true;
                            let Some(p) = dom.parent(node) else {
                                return false;
                            };
                            p
                        }
                        _ => return false,
                    }
                }
                Change::Freed(_) => continue,
            };
            let Some(root) = owner(parent) else {
                return false;
            };
            roots.insert(root);
        }
        if !text_change
            || roots.is_empty()
            || roots.len() >= self.boxes.len()
            || restyled
                .iter()
                .any(|n| owner(*n).is_none_or(|id| !roots.contains(&id)))
        {
            return false;
        }
        let mut replacements = Vec::with_capacity(roots.len());
        for id in roots {
            let b = &self.boxes[id];
            let (Some(node), Some(context)) = (b.node, b.inline.as_ref()) else {
                return false;
            };
            let Some(el) = dom.element(node) else {
                return false;
            };
            if b.kind != BoxKind::InlineRoot
                || !b.children.is_empty()
                || !context.boxes.is_empty()
                || !el.is_html()
                || !dom.is_connected(node)
                || el.shadow_root.is_some()
                || el.template_contents.is_some()
                || matches!(
                    &*el.name.local,
                    "slot" | "details" | "summary" | "ruby" | "rt" | "rp"
                )
                || crate::construct::is_replaced(dom, node)
            {
                return false;
            }
            let Some(style) = input.styles.plain_flow_style(node) else {
                return false;
            };
            if !same_layout(&b.style, &style) || style.clone_display().is_list_item() {
                return false;
            }
            let mut collect = Collect {
                tree: self,
                input,
                id,
                inserted: &inserted,
                owners: Vec::new(),
                visible: false,
            };
            let Some(children) = collect.children(node, 0) else {
                return false;
            };
            if !collect.visible {
                return false;
            }
            replacements.push(Replacement {
                id,
                style,
                children,
                owners: collect.owners,
                constraints: context.flow_input,
            });
        }

        let Some((mut reused, mut local)) =
            self.validate_text_reflow(replacements.iter().all(|v| v.constraints.is_some()))
        else {
            return false;
        };
        // A text node can move between two edited roots. Remove all
        // former owners before publishing the newly validated groups.
        for node in removed {
            self.inline_owner.remove(node);
            self.inline_styles.remove(node);
        }
        let mut changed = Vec::with_capacity(replacements.len());
        for Replacement {
            id,
            style,
            children,
            owners,
            constraints,
        } in replacements
        {
            changed.push(id);
            reused.shaped -= 1;
            reused.reshaped += 1;
            let b = &mut self.boxes[id];
            b.style = style;
            if b.inline.take().is_some_and(|c| c.line_inputs.is_some()) {
                reused.kept_lines -= 1
            }
            for node in owners {
                self.inline_owner.insert(node, id);
                self.inline_styles.remove(node);
            }
            let context = InlineContext::build(self, dom, input.styles, id, children, None);
            self.boxes[id].inline = Some(context);
            if local && let Some(constraints) = constraints {
                local = self.reflow_text_leaf(id, constraints);
            }
        }
        self.finish_text_reflow(changed.into_iter(), reused, local);
        true
    }
}
