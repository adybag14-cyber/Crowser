//! `IntersectionObserver` (<https://w3c.github.io/IntersectionObserver/>).
//!
//! Project the target and each clipping ancestor into viewport
//! coordinates, then compare against the expanded intersection root.

use std::cell::{Cell, RefCell};

use catpaw_dom::{Dom, NodeId, NodeKind};
use catpaw_js::{Callback, Exception, Fallible, ObjectId, Value};

use crate::element::RectObject;
use crate::event_loop;
use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, layout, platform_object};

/// One side of a root margin.
#[derive(Clone, Copy)]
enum Margin {
    Px(f64),
    Percent(f64),
}

impl Margin {
    fn resolve(self, basis: f64) -> f64 {
        match self {
            Margin::Px(px) => px,
            Margin::Percent(percent) => basis * percent / 100.0,
        }
    }
}

/// Top, right, bottom, left.
type Margins = [Margin; 4];

/// <https://w3c.github.io/IntersectionObserver/#parse-a-margin>
fn parse_margins(text: &str, name: &str) -> Fallible<Margins> {
    let invalid = || {
        Exception::dom(
            "SyntaxError",
            format!("{name} must be specified in pixels or percent."),
        )
    };
    let mut sides = Vec::new();
    for token in text.split_ascii_whitespace() {
        let token = token.to_ascii_lowercase();
        let (number, unit) = ["px", "in", "pc", "pt", "cm", "mm", "q", "%"]
            .into_iter()
            .find_map(|unit| token.strip_suffix(unit).map(|number| (number, unit)))
            .ok_or_else(invalid)?;
        let numeric = number.contains(|c: char| c.is_ascii_digit())
            && number
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e'));
        let value = number
            .parse::<f64>()
            .ok()
            .filter(|v| numeric && v.is_finite());
        let value = value.ok_or_else(invalid)?;
        let scale = match unit {
            "in" => 96.,
            "pc" => 16.,
            "pt" => 96. / 72.,
            "cm" => 96. / 2.54,
            "mm" => 96. / 25.4,
            "q" => 96. / 101.6,
            _ => 1.,
        };
        sides.push(if unit == "%" {
            Margin::Percent(value)
        } else {
            let px = (value * scale).trunc();
            if !px.is_finite() {
                return Err(invalid());
            }
            Margin::Px(if px == 0. { 0. } else { px })
        });
    }
    Ok(match sides[..] {
        [] => [Margin::Px(0.0); 4],
        [all] => [all; 4],
        [vertical, horizontal] => [vertical, horizontal, vertical, horizontal],
        [top, horizontal, bottom] => [top, horizontal, bottom, horizontal],
        [top, right, bottom, left] => [top, right, bottom, left],
        _ => {
            return Err(Exception::dom(
                "SyntaxError",
                format!("{name} takes at most four values."),
            ));
        }
    })
}

fn serialize_margins(margins: &Margins) -> String {
    let sides: Vec<String> = margins
        .iter()
        .map(|side| match side {
            Margin::Px(px) => format!("{px}px"),
            Margin::Percent(percent) => format!("{percent}%"),
        })
        .collect();
    sides.join(" ")
}

#[derive(Clone, Copy)]
enum Root {
    /// The page's viewport.
    Implicit,
    Document(NodeId),
    Element(NodeId),
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

const EMPTY: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
};

fn rect_object(page: &PageState, rect: Rect) -> ObjectId {
    page.alloc(RectObject {
        iface: InterfaceId::DOMRectReadOnly,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    })
}

struct Target {
    node: NodeId,
    /// -1 until the target has been looked at.
    previous_threshold_index: i32,
    previous_is_intersecting: bool,
    previous_visible: bool,
    last_observed: f64,
}

pub struct IntersectionObserverObject {
    callback: Callback,
    root: Root,
    root_margin: Margins,
    scroll_margin: Margins,
    thresholds: Vec<f64>,
    delay: i32,
    track_visibility: bool,
    targets: Vec<Target>,
    /// Entries waiting to be delivered.
    queued: Vec<ObjectId>,
}
platform_object!(IntersectionObserverObject, IntersectionObserver);

impl Rect {
    fn from_layout(rect: catpaw_layout::Rect) -> Self {
        Self {
            x: f64::from(rect.x),
            y: f64::from(rect.y),
            width: f64::from(rect.width),
            height: f64::from(rect.height),
        }
    }

    fn area(&self) -> f64 {
        self.width * self.height
    }

    /// The overlap of two rectangles, or `None` when they are apart. Edges
    /// that touch count as overlapping with no area.
    fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right >= x && bottom >= y).then_some(Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

impl Rect {
    fn expand(self, margins: Margins, base: Rect) -> Self {
        // Match Chromium's per-axis percentages on non-square roots.
        // Use the undilated dimensions even when combining both margins.
        let [top, right, bottom, left] = margins;
        let (top, bottom) = (top.resolve(base.height), bottom.resolve(base.height));
        let (left, right) = (left.resolve(base.width), right.resolve(base.width));
        Self {
            x: self.x - left,
            y: self.y - top,
            width: (self.width + left + right).max(0.),
            height: (self.height + top + bottom).max(0.),
        }
    }
}

fn viewport_rect(
    page: &PageState,
    tree: &catpaw_layout::LayoutTree,
    id: catpaw_layout::BoxId,
    rect: catpaw_layout::Rect,
) -> Rect {
    let mut rect = tree.visual_rect(id, rect);
    if tree.fixed_ancestor(id).is_none() {
        let (sx, sy) = layout::window_scroll(page);
        rect = rect.translate(-sx, -sy);
    }
    Rect::from_layout(rect)
}

fn root_bounds_of(
    page: &PageState,
    root: Root,
    root_margin: Margins,
    scroll_margin: Margins,
) -> Option<Rect> {
    let (base, scrolls) = match root {
        Root::Element(element) => layout::with_layout(page, |tree, dom| {
            let id = tree.box_of(element)?;
            if !tree.clips_overflow(id)
                && let Some(mut bounds) = tree.bounding_rect(dom, element)
            {
                if tree.fixed_ancestor(id).is_none() {
                    let (x, y) = layout::window_scroll(page);
                    bounds = bounds.translate(-x, -y);
                }
                return Some((Rect::from_layout(bounds), false));
            }
            let rect = if tree.clips_overflow(id) {
                tree.padding_box(id)
            } else {
                tree.border_box(id)
            };
            Some((
                viewport_rect(page, tree, id, rect),
                tree.is_scroll_container(id),
            ))
        })?,
        Root::Implicit | Root::Document(_) => (
            Rect {
                x: 0.,
                y: 0.,
                width: f64::from(page.viewport_size().0),
                height: f64::from(page.viewport_size().1),
            },
            true,
        ),
    };
    let expanded = base.expand(root_margin, base);
    Some(if scrolls {
        expanded.expand(scroll_margin, base)
    } else {
        expanded
    })
}

/// What one observation of a target found.
#[derive(Clone, Copy)]
struct Observation {
    rendered: bool,
    bounding: Rect,
    intersection: Rect,
    ratio: f64,
    is_intersecting: bool,
    visible: bool,
}

fn hidden() -> Observation {
    Observation {
        rendered: false,
        bounding: EMPTY,
        intersection: EMPTY,
        ratio: 0.,
        is_intersecting: false,
        visible: false,
    }
}

/// A same-origin target imported into its embedding realm keeps the
/// child viewport as its coordinate system. Clip through the visible
/// part of the embedding element, translated into that viewport.
fn observe_child(
    page: &PageState,
    target: NodeId,
    root_bounds: Option<Rect>,
    margin: Margins,
) -> Option<Observation> {
    let owner = {
        let dom = page.dom.borrow();
        if !dom.contains(target) {
            return None;
        }
        page.frames.document_owner(dom.owner_document(target))?
    };
    let (left, top, w, h) = crate::agent::frame_content_box(page, owner)?;
    let owner_obs = observe(page, Root::Implicit, root_bounds, margin, owner);
    let child_bounds = Rect {
        x: 0.,
        y: 0.,
        width: w.into(),
        height: h.into(),
    };
    let mut clip = owner_obs.intersection;
    clip.x -= f64::from(left);
    clip.y -= f64::from(top);
    let clip = owner_obs
        .is_intersecting
        .then_some(clip)
        .and_then(|r| r.intersection(&child_bounds));
    layout::with_frame_layout(page, target, |_, tree, dom, node| {
        let Some(bounds) = tree.bounding_rect(dom, node) else {
            return hidden();
        };
        let bounding = Rect::from_layout(bounds);
        let mut area = clip.and_then(|r| r.intersection(&bounding));
        let mut current = tree.box_of(node).and_then(|id| tree.layout_parent(id));
        while let Some(id) = current {
            if tree.clips_overflow(id) && tree.root() != Some(id) {
                let mut r = Rect::from_layout(tree.visual_rect(id, tree.padding_box(id)));
                if tree.is_scroll_container(id) {
                    r = r.expand(margin, r);
                }
                area = area.and_then(|a| a.intersection(&r));
            }
            current = tree.layout_parent(id);
        }
        Observation {
            rendered: true,
            bounding,
            intersection: area.unwrap_or(EMPTY),
            ratio: area.map_or(0., |v| {
                if bounding.area() > 0. {
                    (v.area() / bounding.area()).clamp(0., 1.)
                } else {
                    1.
                }
            }),
            is_intersecting: area.is_some(),
            visible: false,
        }
    })
}

fn observe(
    page: &PageState,
    root: Root,
    root_bounds: Option<Rect>,
    scroll_margin: Margins,
    target: NodeId,
) -> Observation {
    let Some(root_bounds) = root_bounds else {
        return hidden();
    };
    layout::with_layout(page, |tree, dom| {
        let graphic_target = tree.box_of(target).is_none() && tree.svg_owner(target).is_some();
        let bounds = if graphic_target {
            tree.svg_intersection_bounds(target)
        } else {
            tree.bounding_rect(dom, target)
        };
        let Some(mut bounds) = bounds else {
            return hidden();
        };
        let principal = tree.box_of(target);
        let graphic = tree.svg_owner(target);
        let Some(owner) = principal
            .or(graphic)
            .or_else(|| tree.inline_container(target))
        else {
            return hidden();
        };
        if tree.fixed_ancestor(owner).is_none() {
            let (sx, sy) = layout::window_scroll(page);
            bounds = bounds.translate(-sx, -sy);
        }
        let bounding = Rect::from_layout(bounds);
        let stop = match root {
            Root::Element(el) => tree.box_of(el),
            _ => None,
        };
        let mut visible = Some(bounding);
        if graphic_target {
            for clip in tree.svg_intersection_clips(dom, target) {
                let rect = viewport_rect(page, tree, owner, clip);
                visible = visible.and_then(|r| r.intersection(&rect));
            }
        }
        if let Some(id) = principal
            && let Some(clip) = tree.intersection_clip(id)
        {
            visible = if clip.width <= 0. || clip.height <= 0. {
                None
            } else {
                bounding.intersection(&viewport_rect(page, tree, id, clip))
            };
        }
        let mut current = if principal.is_some() {
            tree.layout_parent(owner)
        } else {
            Some(owner)
        };
        // Walk layout ancestry so a positioned descendant which escapes
        // an intervening overflow clip is handled by its containing block.
        while let Some(id) = current {
            if stop == Some(id) {
                break;
            }
            if let Some(clip) = tree.intersection_clip(id) {
                visible = if clip.width <= 0. || clip.height <= 0. {
                    None
                } else {
                    let mut r = viewport_rect(page, tree, id, clip);
                    if tree.is_scroll_container(id) {
                        r = r.expand(scroll_margin, r);
                    }
                    visible.and_then(|v| v.intersection(&r))
                };
            }
            if tree.clips_overflow(id) && tree.root() != Some(id) {
                let mut clip = viewport_rect(page, tree, id, tree.padding_box(id));
                if tree.is_scroll_container(id) {
                    clip = clip.expand(scroll_margin, clip);
                }
                let (clip_x, clip_y) = tree.clip_axes(id);
                visible = visible.and_then(|r| {
                    if !clip_x {
                        clip.x = r.x;
                        clip.width = r.width;
                    }
                    if !clip_y {
                        clip.y = r.y;
                        clip.height = r.height;
                    }
                    r.intersection(&clip)
                });
            }
            current = tree.layout_parent(id);
        }
        if stop.is_some() && stop != current {
            return hidden();
        }
        let intersection = visible.and_then(|r| r.intersection(&root_bounds));
        let ratio = match intersection {
            None => 0.,
            Some(r) if bounding.area() > 0. => (r.area() / bounding.area()).clamp(0., 1.),
            Some(_) => 1.,
        };
        Observation {
            rendered: true,
            bounding,
            intersection: intersection.unwrap_or(EMPTY),
            ratio,
            is_intersecting: intersection.is_some(),
            visible: false,
        }
    })
}

/// Use the same nested-scroll clipping and projected bounds for lazy loads.
pub(crate) fn near_viewport(page: &PageState, element: NodeId) -> bool {
    let margin = [Margin::Px(1250.); 4];
    let bounds = root_bounds_of(page, Root::Implicit, [Margin::Px(0.); 4], margin);
    observe(page, Root::Implicit, bounds, margin, element).is_intersecting
}

pub struct IntersectionObserverEntryObject {
    time: f64,
    root_bounds: Rect,
    observation: Observation,
    target: NodeId,
}
platform_object!(IntersectionObserverEntryObject, IntersectionObserverEntry);

/// The page's intersection observer state.
#[derive(Default)]
pub(crate) struct Observers {
    /// The observers that have targets, in the order they began observing.
    observing: RefCell<Vec<ObjectId>>,
    /// The observers that have entries to deliver.
    notify: RefCell<Vec<ObjectId>>,
    /// The task that delivers them is queued.
    task_queued: Cell<bool>,
    /// The DOM version the last update looked at.
    seen: Cell<Option<u64>>,
    wakeup: Cell<Option<(i32, f64)>>,
}

/// Asks for a frame if targets may have moved since the last update: the
/// document or a scroll position changed. Called by the event loop before
/// it decides what to wait for.
pub(crate) fn request_frame_if_stale(page: &PageState) {
    let state = &page.intersection;
    if state.observing.borrow().is_empty() {
        return;
    }
    if state.seen.get() != Some(layout::geometry_version(page)) {
        event_loop::request_frame(page);
    }
}

/// Whether `target` is rendered inside `root`.
fn intersects(dom: &Dom, root: Root, target: NodeId) -> bool {
    if !dom.contains(target) {
        return false;
    }
    match root {
        Root::Implicit => dom.is_connected(target),
        Root::Document(document) => dom.root_of(target) == document,
        Root::Element(root) => dom.ancestors(target).any(|ancestor| ancestor == root),
    }
}

/// <https://w3c.github.io/IntersectionObserver/#update-intersection-observations-algo>,
/// part of a frame.
pub(crate) fn update(cx: &mut Cx<'_>) {
    let page = cx.page;
    let observers = page.intersection.observing.borrow().clone();
    if observers.is_empty() {
        return;
    }
    page.intersection
        .seen
        .set(Some(layout::geometry_version(page)));
    let time = page.clock.now();
    for observer in observers {
        // Geometry is computed with the object arena free: a layout can
        // touch other objects (adopted style sheets).
        let snapshot = page.try_with::<IntersectionObserverObject, _>(observer, |o| {
            let targets: Vec<_> = o
                .targets
                .iter()
                .map(|t| {
                    (
                        t.node,
                        t.previous_threshold_index,
                        t.previous_is_intersecting,
                        t.previous_visible,
                        t.last_observed,
                    )
                })
                .collect();
            (
                o.root,
                o.root_margin,
                o.scroll_margin,
                o.thresholds.clone(),
                o.delay,
                o.track_visibility,
                targets,
            )
        });
        let Some((root, root_margin, scroll_margin, thresholds, delay, track, targets)) = snapshot
        else {
            continue;
        };
        let root_in_document = {
            let dom = page.dom.borrow();
            match root {
                Root::Implicit => true,
                Root::Document(r) | Root::Element(r) => dom.contains(r) && dom.is_connected(r),
            }
        };
        // An observer whose root is out of the document is passed over.
        if !root_in_document {
            continue;
        }
        let root_bounds = root_bounds_of(page, root, root_margin, scroll_margin);
        let mut changed = Vec::new();
        let mut states = Vec::with_capacity(targets.len());
        for (node, previous_index, previous_intersecting, previous_visible, last) in targets {
            let intersecting = {
                let dom = page.dom.borrow();
                intersects(&dom, root, node)
            };
            let child = if matches!(root, Root::Implicit) {
                observe_child(page, node, root_bounds, scroll_margin)
            } else {
                None
            };
            let mut observation = child.unwrap_or_else(|| {
                if intersecting {
                    observe(page, root, root_bounds, scroll_margin, node)
                } else {
                    hidden()
                }
            });
            // The threshold gates isIntersecting, not the reported ratio.
            // Touching edges still intersect at the default threshold of 0.
            observation.is_intersecting &= observation.ratio >= thresholds[0];
            if track && observation.is_intersecting {
                let r = observation.intersection;
                observation.visible = crate::visibility::visible(
                    page,
                    node,
                    catpaw_layout::Rect::new(
                        r.x as f32,
                        r.y as f32,
                        r.width as f32,
                        r.height as f32,
                    ),
                );
            }
            let index = thresholds
                .iter()
                .position(|&threshold| threshold > observation.ratio)
                .unwrap_or(thresholds.len()) as i32;
            let due = last + f64::from(delay);
            let notify = index != previous_index
                || observation.is_intersecting != previous_intersecting
                || observation.visible != previous_visible;
            if time < due {
                if notify {
                    request_update_at(page, due, time);
                }
                continue;
            }
            if notify {
                changed.push((node, observation));
            }
            states.push((
                node,
                index,
                observation.is_intersecting,
                observation.visible,
            ));
        }
        let _ = page.try_with::<IntersectionObserverObject, _>(observer, |o| {
            for (node, index, intersecting, visible) in &states {
                if let Some(target) = o.targets.iter_mut().find(|t| t.node == *node) {
                    target.previous_threshold_index = *index;
                    target.previous_is_intersecting = *intersecting;
                    target.previous_visible = *visible;
                    target.last_observed = time;
                }
            }
        });

        if changed.is_empty() {
            continue;
        }
        let entries: Vec<ObjectId> = changed
            .into_iter()
            .map(|(target, observation)| {
                page.alloc(IntersectionObserverEntryObject {
                    time,
                    root_bounds: if observation.rendered {
                        root_bounds.unwrap_or(EMPTY)
                    } else {
                        EMPTY
                    },
                    observation,
                    target,
                })
            })
            .collect();
        let was_empty = page.try_with::<IntersectionObserverObject, _>(observer, |o| {
            let was_empty = o.queued.is_empty();
            o.queued.extend(entries);
            was_empty
        });
        if was_empty == Some(true) {
            // Entries keep their observer alive until they are delivered.
            cx.pin(observer);
            page.intersection.notify.borrow_mut().push(observer);
        }
        if !page.intersection.task_queued.replace(true) {
            event_loop::queue_task(page, "intersection observer", notify);
        }
    }
}

/// <https://w3c.github.io/IntersectionObserver/#notify-intersection-observers-algo>
fn notify(cx: &mut Cx<'_>) {
    let page = cx.page;
    page.intersection.task_queued.set(false);
    let observers = std::mem::take(&mut *page.intersection.notify.borrow_mut());
    for observer in observers {
        let taken = page.try_with::<IntersectionObserverObject, _>(observer, |o| {
            (o.callback.clone(), std::mem::take(&mut o.queued))
        });
        let Some((callback, entries)) = taken else {
            continue;
        };
        // Taken with `takeRecords()` in the meantime.
        if entries.is_empty() {
            continue;
        }
        let entries = Value::Array(entries.into_iter().map(Value::Object).collect());
        let this = Value::Object(observer);
        if let Err(e) = cx.script.call(&callback, &this, &[entries, this.clone()]) {
            cx.report_exception(&e);
        }
        cx.unpin(observer);
    }
}

fn request_update_at(page: &PageState, due: f64, now: f64) {
    let timer = &page.intersection.wakeup;
    if let Some((id, scheduled)) = timer.get() {
        if scheduled <= due {
            return;
        }
        event_loop::clear_timer(page, id);
    }
    let action = event_loop::TimerAction::Native(std::rc::Rc::new(|cx| {
        cx.page.intersection.wakeup.set(None);
        if !cx.page.intersection.observing.borrow().is_empty() {
            event_loop::request_frame(cx.page);
        }
    }));
    let id = event_loop::set_timer(page, action, (due - now).ceil().max(1.) as i32, false);
    timer.set(Some((id, due)));
}

pub fn delay(cx: &Cx<'_>, id: ObjectId) -> Fallible<i32> {
    observer(cx, id, |o| o.delay)
}
pub fn track_visibility(cx: &Cx<'_>, id: ObjectId) -> Fallible<bool> {
    observer(cx, id, |o| o.track_visibility)
}
pub fn is_visible(cx: &Cx<'_>, id: ObjectId) -> Fallible<bool> {
    entry(cx, id, |e| e.observation.visible)
}

fn observer<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&mut IntersectionObserverObject) -> R,
) -> Fallible<R> {
    cx.page.with::<IntersectionObserverObject, _>(this, f)
}

/// Stops observing the targets `drop` selects.
fn stop_observing(cx: &mut Cx<'_>, this: ObjectId, drop: impl Fn(&Target) -> bool) -> Fallible<()> {
    let stopped = observer(cx, this, |o| {
        let had_targets = !o.targets.is_empty();
        o.targets.retain(|target| !drop(target));
        had_targets && o.targets.is_empty()
    })?;
    if stopped {
        cx.page
            .intersection
            .observing
            .borrow_mut()
            .retain(|o| *o != this);
        cx.unpin(this);
    }
    Ok(())
}

impl web::IntersectionObserverImpl for Web {
    fn constructor(
        cx: &mut Cx<'_>,
        callback: Callback,
        options: web::IntersectionObserverInit,
    ) -> Fallible<ObjectId> {
        let root_margin = parse_margins(&options.root_margin, "rootMargin")?;
        let scroll_margin = parse_margins(&options.scroll_margin, "scrollMargin")?;
        let mut thresholds = match options.threshold {
            web::DoubleOrDoubleSequence::Double(threshold) => vec![threshold],
            web::DoubleOrDoubleSequence::DoubleSequence(thresholds) => thresholds,
        };
        if thresholds.iter().any(|t| !(0.0..=1.0).contains(t)) {
            return Err(Exception::range_error(
                "Threshold values must be numbers between 0 and 1",
            ));
        }
        thresholds.sort_by(f64::total_cmp);
        if thresholds.is_empty() {
            thresholds.push(0.0);
        }
        let root = match options.root {
            None => Root::Implicit,
            Some(web::ElementOrDocument::Document(document)) => Root::Document(document),
            Some(web::ElementOrDocument::Element(element)) => Root::Element(element),
        };
        Ok(cx.page.alloc(IntersectionObserverObject {
            callback,
            root,
            root_margin,
            scroll_margin,
            thresholds,
            track_visibility: options.track_visibility,
            delay: options
                .delay
                .max(if options.track_visibility { 100 } else { 0 }),
            targets: Vec::new(),
            queued: Vec::new(),
        }))
    }

    fn root(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<web::ElementOrDocument>> {
        observer(cx, this, |o| match o.root {
            Root::Implicit => None,
            Root::Document(document) => Some(web::ElementOrDocument::Document(document)),
            Root::Element(element) => Some(web::ElementOrDocument::Element(element)),
        })
    }

    fn root_margin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        observer(cx, this, |o| serialize_margins(&o.root_margin))
    }

    fn scroll_margin(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        observer(cx, this, |o| serialize_margins(&o.scroll_margin))
    }

    fn thresholds(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<f64>> {
        observer(cx, this, |o| o.thresholds.clone())
    }

    fn observe(cx: &mut Cx<'_>, this: ObjectId, target: NodeId) -> Fallible<()> {
        if !matches!(cx.dom().kind(target), NodeKind::Element(_)) {
            return Err(Exception::type_error("The target is not an element"));
        }
        let started = observer(cx, this, |o| {
            if o.targets.iter().any(|t| t.node == target) {
                return None;
            }
            o.targets.push(Target {
                node: target,
                previous_threshold_index: -1,
                previous_is_intersecting: false,
                previous_visible: false,
                last_observed: f64::NEG_INFINITY,
            });
            Some(o.targets.len() == 1)
        })?;
        match started {
            None => return Ok(()),
            Some(true) => {
                // An observer is kept alive by what it observes.
                cx.pin(this);
                cx.page.intersection.observing.borrow_mut().push(this);
            }
            Some(false) => {}
        }
        // The first look at the target happens in the next frame.
        event_loop::request_frame(cx.page);
        Ok(())
    }

    fn unobserve(cx: &mut Cx<'_>, this: ObjectId, target: NodeId) -> Fallible<()> {
        stop_observing(cx, this, |t| t.node == target)
    }

    fn disconnect(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        stop_observing(cx, this, |_| true)
    }

    fn take_records(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        let entries = observer(cx, this, |o| std::mem::take(&mut o.queued))?;
        if !entries.is_empty() {
            cx.page
                .intersection
                .notify
                .borrow_mut()
                .retain(|o| *o != this);
            cx.unpin(this);
        }
        Ok(entries)
    }
}

fn entry<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&IntersectionObserverEntryObject) -> R,
) -> Fallible<R> {
    cx.page
        .with::<IntersectionObserverEntryObject, _>(this, |e| f(e))
}

impl web::IntersectionObserverEntryImpl for Web {
    fn time(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        entry(cx, this, |e| e.time)
    }

    fn root_bounds(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
        let bounds = entry(cx, this, |e| e.root_bounds)?;
        Ok(Some(rect_object(cx.page, bounds)))
    }

    fn bounding_client_rect(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        let rect = entry(cx, this, |e| e.observation.bounding)?;
        Ok(rect_object(cx.page, rect))
    }

    fn intersection_rect(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        let rect = entry(cx, this, |e| e.observation.intersection)?;
        Ok(rect_object(cx.page, rect))
    }

    fn is_intersecting(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        entry(cx, this, |e| e.observation.is_intersecting)
    }

    fn intersection_ratio(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        entry(cx, this, |e| e.observation.ratio)
    }

    fn target(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<NodeId> {
        entry(cx, this, |e| e.target)
    }
}
