//! CSS Scroll Snap. Coordinates are physical CSS pixels in scroll space.
//! https://drafts.csswg.org/css-scroll-snap-1/#snap-model
use crate::{BoxId, LayoutTree, NodeId, Positioning, Rect};
use std::collections::HashMap;
use style::values::computed::{ScrollSnapAxis, ScrollSnapStop, ScrollSnapStrictness as Strictness};
use style::values::specified::box_::ScrollSnapAlignKeyword as Align;

/// Stable targets survive replacement of the layout tree.
pub type SnapTargets = [Option<NodeId>; 2];

#[derive(Clone, Copy)]
pub enum SnapIntent {
    /// Only the destination matters (scrollTo, setters).
    To,
    /// Movement has an intended direction (scrollBy, wheel).
    By,
    /// Prefer the target of scrollIntoView.
    Into(NodeId),
    /// Keep a focused element if already aligned, or prefer it on movement.
    Focus(NodeId),
    /// Preserve a previous target through changes to geometry or style.
    Layout(SnapTargets),
}

#[derive(Clone, Copy)]
struct Area {
    node: NodeId,
    align: [Align; 2],
    always: bool,
    start: [f32; 2],
    end: [f32; 2],
}

impl Area {
    fn visible(&self, axis: usize, position: f32, size: f32) -> bool {
        self.start[axis] <= position + size && self.end[axis] >= position
    }
}

struct Selection {
    areas: Vec<Area>,
    size: [f32; 2],
    reverse: [bool; 2],
    proximity: bool,
    current: [f32; 2],
    goal: [f32; 2],
    max: [f32; 2],
    intent: SnapIntent,
}

impl Selection {
    fn position(&self, area: &Area, a: usize) -> Option<f32> {
        let start = area.start[a];
        let end = area.end[a] - self.size[a];
        let value = match area.align[a] {
            Align::None => return None,
            // An area covering the snapport can be scrolled freely inside.
            _ if start < end => self.goal[a].clamp(start, end),
            Align::Center => (start + end) * 0.5,
            Align::Start if self.reverse[a] => end,
            Align::End if self.reverse[a] => start,
            Align::Start => start,
            Align::End => end,
        };
        Some(value.clamp(self.max[a].min(0.), self.max[a].max(0.)))
    }

    fn preferred(&self, area: &Area, a: usize) -> bool {
        match self.intent {
            SnapIntent::Layout(old) => old[a] == Some(area.node),
            SnapIntent::Into(node) => area.node == node,
            SnapIntent::Focus(node) => {
                area.node == node
                    && (self.goal[a] != self.current[a]
                        || self.position(area, a) == Some(self.current[a]))
            }
            _ => false,
        }
    }

    // Pick only candidates whose area can be seen at the other coordinate.
    fn pick(&self, a: usize, cross: f32) -> (f32, Option<NodeId>) {
        let b = 1 - a;
        let delta = self.goal[a] - self.current[a];
        let relative = matches!(self.intent, SnapIntent::By) && delta != 0.;
        let mut best = (self.goal[a], None);
        let mut score = (u8::MAX, f32::INFINITY);
        for area in &self.areas {
            let Some(pos) = self.position(area, a) else {
                continue;
            };
            if !area.visible(b, cross, self.size[b]) {
                continue;
            }
            let distance = (pos - self.goal[a]).abs();
            let movement = pos - self.current[a];
            let ahead = relative && movement * delta > 0.;
            // A stop traps relative scrolling at the *first* such area.
            let rank = if self.preferred(area, a) {
                (0, distance)
            } else if ahead && area.always && movement.abs() <= delta.abs() {
                (1, movement.abs())
            } else if self.proximity && distance > self.size[a] / 3. {
                continue;
            } else if relative && !ahead {
                (3, distance)
            } else {
                (2, distance)
            };
            if rank < score {
                score = rank;
                best = (pos, Some(area.node));
            }
        }
        best
    }

    fn choose(&self) -> ((f32, f32), SnapTargets) {
        let mut pos = self.goal;
        let mut targets = [None, None];
        // Try the closer axis first and constrain the other to its final
        // position. For diagonal moves the destination may see no area at
        // all. In that case find the closest reachable pair on one box.
        let x = self.pick(0, pos[1]);
        let y = self.pick(1, pos[0]);
        if x.1.is_none() && y.1.is_none() {
            let mut best = (u8::MAX, f32::INFINITY);
            for area in &self.areas {
                let (Some(px), Some(py)) = (self.position(area, 0), self.position(area, 1)) else {
                    continue;
                };
                let distance = (px - self.goal[0]).hypot(py - self.goal[1]);
                let preferred = self.preferred(area, 0) || self.preferred(area, 1);
                if !preferred
                    && self.proximity
                    && ((px - self.goal[0]).abs() > self.size[0] / 3.
                        || (py - self.goal[1]).abs() > self.size[1] / 3.)
                {
                    continue;
                }
                let rank = (u8::from(!preferred), distance);
                if rank < best {
                    best = rank;
                    targets = [Some(area.node); 2];
                    pos = [px, py];
                }
            }
        } else {
            let first = usize::from(
                x.1.is_none() || (y.1.is_some() && (y.0 - pos[1]).abs() < (x.0 - pos[0]).abs()),
            );
            let second = 1 - first;
            (pos[first], targets[first]) = [x, y][first];
            (pos[second], targets[second]) = self.pick(second, pos[first]);
            (pos[first], targets[first]) = self.pick(first, pos[second]);
        }
        ((pos[0], pos[1]), targets)
    }
}

impl LayoutTree {
    pub fn snap_containers(&self) -> &[BoxId] {
        &self.snap_containers
    }

    pub fn snap_position(
        &self,
        id: BoxId,
        port: Rect,
        current: (f32, f32),
        goal: (f32, f32),
        max: (f32, f32),
        intent: SnapIntent,
    ) -> ((f32, f32), SnapTargets) {
        let snap = self.get(id).style.get_box().scroll_snap_type;
        let goal = self.clamp_scroll(id, goal, max);
        if snap.strictness == Strictness::None {
            return (goal, [None, None]);
        }
        let (view, vertical, rl, rtl) = self.scroll_region(id, port);
        let [left, up] = self.scroll_reversed(id);
        let axes = match snap.axis {
            ScrollSnapAxis::X => [true, false],
            ScrollSnapAxis::Y => [false, true],
            ScrollSnapAxis::Inline => [!vertical, vertical],
            ScrollSnapAxis::Block => [vertical, !vertical],
            ScrollSnapAxis::Both => [true, true],
        };
        let mut areas = Vec::new();
        let mut pending = self.children(id).to_vec();
        if self.root() == Some(id) {
            pending.extend_from_slice(self.viewport_positioned());
        }
        pending.reverse();
        while let Some(child) = pending.pop() {
            let b = self.get(child);
            if b.positioning == Positioning::Fixed {
                continue;
            }
            let style = b.style.get_box();
            let align = style.scroll_snap_align;
            if let Some(node) = b.node
                && (align.block != Align::None || align.inline != Align::None)
            {
                let mut align = if vertical {
                    [align.block, align.inline]
                } else {
                    [align.inline, align.block]
                };
                for i in 0..2 {
                    if !axes[i] {
                        align[i] = Align::None;
                    }
                }
                let rect =
                    self.scroll_target(node, self.visual_rect(child, self.border_box(child)));
                let x = rect.x - view.x + current.0;
                let y = rect.y - view.y + current.1;
                areas.push(Area {
                    node,
                    align,
                    always: style.scroll_snap_stop == ScrollSnapStop::Always,
                    start: [x, y],
                    end: [x + rect.width, y + rect.height],
                });
            }
            // A non-scrolling snap container still captures its descendants.
            if style.scroll_snap_type.strictness == Strictness::None
                && !self.is_scroll_container(child)
            {
                pending.extend(self.children(child).iter().rev().copied());
            }
        }
        Selection {
            areas,
            size: [view.width, view.height],
            reverse: if vertical { [rl, rtl] } else { [rtl, false] },
            proximity: snap.strictness == Strictness::Proximity,
            current: [current.0, current.1],
            goal: [goal.0, goal.1],
            max: [
                if left { -max.0 } else { max.0 },
                if up { -max.1 } else { max.1 },
            ],
            intent,
        }
        .choose()
    }

    /// Reposition descendants after snapping without re-running the formatter.
    pub fn replace_scrolls(&mut self, window: (f32, f32), offsets: &HashMap<NodeId, (f32, f32)>) {
        self.window_scroll = window;
        self.scroll_offsets.clone_from(offsets);
        crate::query::place(self);
    }
}
