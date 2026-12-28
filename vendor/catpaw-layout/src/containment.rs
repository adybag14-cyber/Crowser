//! Per-document size memory and visibility decisions. Forced geometry
//! reads are separate trees and never modify the painted tree.
use super::*;
use std::collections::HashSet;
use style::values::computed::{ContainIntrinsicSize as Intrinsic, ContentVisibility};

#[derive(Clone, Default, PartialEq)]
pub struct ContainmentState {
    pub remembered: HashMap<NodeId, [Option<f32>; 2]>,
    pub auto_skipped: HashSet<NodeId>,
    pub force: HashSet<NodeId>,
}

pub(super) fn auto(value: Intrinsic) -> bool {
    matches!(value, Intrinsic::AutoNone | Intrinsic::AutoLength(_))
}

impl LayoutTree {
    pub fn skips_contents(&self, node: NodeId) -> bool {
        self.skipping.contains_key(&node)
    }

    pub fn skipped_ancestor(
        &self,
        dom: &Dom,
        element: NodeId,
        including_self: bool,
    ) -> Option<bool> {
        if self.skipping.is_empty() {
            return None;
        }
        let mut automatic = false;
        for id in including_self.then_some(element).into_iter().chain(
            std::iter::successors(dom.flat_parent(element), |&n| dom.flat_parent(n))
                .take(dom.len()),
        ) {
            if let Some(auto) = self.skipping.get(&id) {
                if !*auto {
                    return Some(false);
                }
                automatic = true;
            }
        }
        automatic.then_some(true)
    }

    /// Report the visible padding-box neighborhood. Keep the pre-render
    /// margin relative to the viewport, including when a frame is resized.
    pub fn auto_visibility(&self, dom: &Dom, focused: Option<NodeId>) -> HashMap<NodeId, bool> {
        let mut states = HashMap::new();
        for &id in &self.auto_candidates {
            let b = &self.boxes[id];
            let Some(node) = b.node else { continue };
            if b.style.clone_content_visibility() != ContentVisibility::Auto {
                continue;
            }
            let bounds = self.border_box(id);
            let (sx, sy) = if self.fixed_ancestor(id).is_some() {
                (0., 0.)
            } else {
                self.window_scroll
            };
            let (w, h) = (self.viewport.width, self.viewport.height);
            let nearby = bounds.right() >= sx - w
                && bounds.x <= sx + w * 2.
                && bounds.bottom() >= sy - h
                && bounds.y <= sy + h * 2.;
            let relevant = |n: NodeId| node == n || dom.ancestors(n).any(|a| a == node);
            let active = focused.filter(|&n| dom.contains(n)).is_some_and(relevant)
                || dom.top_layer().iter().any(|&(n, _)| relevant(n));
            states.insert(node, !nearby && !active);
        }
        states
    }

    /// Record logical content-box sizes at rendering opportunities.
    /// An element keeps its size even if its writing mode changes.
    pub fn remember_intrinsic_sizes(&self, dom: &Dom, state: &mut ContainmentState) {
        state.remembered.retain(|&n, _| dom.contains(n));
        state.remembered.retain(|&node, _| {
            self.box_of(node).is_none_or(|id| {
                let style = &self.boxes[id].style;
                auto(style.clone_contain_intrinsic_width())
                    || auto(style.clone_contain_intrinsic_height())
            })
        });
        for &id in &self.size_candidates {
            let b = &self.boxes[id];
            let Some(node) = b.node else { continue };
            let style = &b.style;
            let vertical = style.writing_mode.is_vertical();
            let mut enabled = [
                auto(style.clone_contain_intrinsic_width()),
                auto(style.clone_contain_intrinsic_height()),
            ];
            if vertical {
                enabled.swap(0, 1)
            }
            if !enabled[0] && !enabled[1] {
                state.remembered.remove(&node);
                continue;
            }
            if self.skipping.contains_key(&node) {
                continue;
            }
            let remembered = state.remembered.entry(node).or_default();
            let rect = self.content_box(id);
            let logical = if vertical {
                [rect.height, rect.width]
            } else {
                [rect.width, rect.height]
            };
            for axis in 0..2 {
                if !enabled[axis] {
                    remembered[axis] = None
                } else {
                    remembered[axis] = Some(logical[axis].max(0.))
                }
            }
        }
    }
}
