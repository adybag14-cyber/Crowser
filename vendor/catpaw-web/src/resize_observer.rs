//! `ResizeObserver` (<https://drafts.csswg.org/resize-observer/>).
//!
//! Observations are gathered in a frame, after animation callbacks: each
//! target's box is measured against the size last reported for it, and the
//! observers with changes are called with their entries, at once. An
//! element that is not rendered has no size, which it reports once.

use std::cell::{Cell, RefCell};

use catpaw_dom::{NodeId, NodeKind};
use catpaw_js::{Callback, Exception, Fallible, ObjectId, Value};

use crate::element::RectObject;
use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, layout, platform_object};

/// One observed element.
struct Target {
    node: NodeId,
    box_: web::ResizeObserverBoxOptions,
    /// The size last reported for the watched box, `(inline, block)`.
    /// A negative initial value distinguishes a first empty box from a
    /// repeated observation of an empty box.
    last: (f32, f32),
}

pub struct ResizeObserverObject {
    callback: Callback,
    targets: Vec<Target>,
}
platform_object!(ResizeObserverObject, ResizeObserver);

/// The sizes of one element's boxes.
#[derive(Clone, Copy, Default)]
struct Sizes {
    /// Padding-edge offsets and content size, the entry's `contentRect`.
    content_x: f32,
    content_y: f32,
    physical: (f32, f32),
    content: (f32, f32),
    border: (f32, f32),
    device: (f32, f32),
}

pub struct ResizeObserverEntryObject {
    target: NodeId,
    sizes: Sizes,
}
platform_object!(ResizeObserverEntryObject, ResizeObserverEntry);

pub struct ResizeObserverSizeObject {
    inline: f32,
    block: f32,
}
platform_object!(ResizeObserverSizeObject, ResizeObserverSize);

/// The page's resize observer state.
#[derive(Default)]
pub(crate) struct Observers {
    /// The observers with targets, in the order they began observing.
    observing: RefCell<Vec<ObjectId>>,
    /// The geometry version the last gathering looked at.
    seen: Cell<Option<u64>>,
}

pub(crate) fn has_observers(page: &PageState) -> bool {
    !page.resize.observing.borrow().is_empty()
}

/// Asks for a frame if sizes may have changed since the last gathering.
pub(crate) fn request_frame_if_stale(page: &PageState) {
    let state = &page.resize;
    if state.observing.borrow().is_empty() {
        return;
    }
    if state.seen.get() != Some(layout::geometry_version(page)) {
        event_loop::request_frame(page);
    }
}

fn measure(page: &PageState, node: NodeId) -> Sizes {
    if !page.dom.borrow().contains(node) {
        return Sizes::default();
    }
    if let Some(result) = layout::with_frame_layout(page, node, |_, tree, dom, child| {
        box_sizes(page, tree, dom, child)
    }) {
        return result;
    }
    if !page.dom.borrow().is_connected(node) {
        return Sizes::default();
    }
    layout::with_layout(page, |tree, dom| box_sizes(page, tree, dom, node))
}

fn box_sizes(
    page: &PageState,
    tree: &catpaw_layout::LayoutTree,
    dom: &catpaw_dom::Dom,
    node: NodeId,
) -> Sizes {
    let dpr = page.config.device_pixel_ratio as f32;
    let Some(id) = tree.box_of(node) else {
        if let Some(r) = tree.svg_resize_bounds(dom, node) {
            let dpr = tree
                .svg_owner(node)
                .map_or(dpr, |owner| tree.get(owner).style.effective_zoom.zoom(dpr));
            return Sizes {
                content_x: 0.,
                content_y: 0.,
                physical: (r.width, r.height),
                content: (r.width, r.height),
                border: (r.width, r.height),
                device: ((r.width * dpr).round(), (r.height * dpr).round()),
            };
        }
        return Sizes::default();
    };
    let item = tree.get(id);
    let zoom = item.style.effective_zoom;
    let logical = |w, h| {
        if item.style.writing_mode.is_vertical() {
            (h, w)
        } else {
            (w, h)
        }
    };
    let border = tree.border_box(id);
    let content = tree.content_box(id);
    let (w, h) = (zoom.unzoom(content.width), zoom.unzoom(content.height));
    Sizes {
        content_x: zoom.unzoom(content.x - tree.padding_box(id).x),
        content_y: zoom.unzoom(content.y - tree.padding_box(id).y),
        physical: (w, h),
        content: logical(w, h),
        border: logical(zoom.unzoom(border.width), zoom.unzoom(border.height)),
        device: logical(
            (content.width * dpr).round(),
            (content.height * dpr).round(),
        ),
    }
}

/// Gathers and broadcasts observations: part of a frame, after animation
/// callbacks.
pub(crate) fn update(cx: &mut Cx<'_>) {
    let page = cx.page;
    if page.resize.observing.borrow().is_empty() {
        return;
    }
    layout::remember_before_observers(page);
    let mut delivered_depth = 0usize;
    let mut rounds = 0usize;
    loop {
        let observers = page.resize.observing.borrow().clone();
        let mut shallowest = usize::MAX;
        let mut skipped = false;
        let mut batches = Vec::new();
        page.resize.seen.set(Some(layout::geometry_version(page)));
        // Freeze every entry before invoking the first callback. A resize
        // caused by a callback belongs to another delivery round.
        for observer in observers {
            let (callback, entries) = {
                // Measured with the object arena free: a layout can touch
                // other objects (adopted style sheets).
                let Some((callback, nodes)) =
                    page.try_with::<ResizeObserverObject, _>(observer, |o| {
                        let nodes: Vec<NodeId> = o.targets.iter().map(|t| t.node).collect();
                        (o.callback.clone(), nodes)
                    })
                else {
                    continue;
                };
                let measured: Vec<(usize, Sizes, usize)> = nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| {
                        !layout::with_layout(page, |tree, dom| {
                            dom.contains(**node)
                                && tree.skipped_ancestor(dom, **node, false).is_some()
                        })
                    })
                    .map(|(i, node)| {
                        let d = page.dom.borrow();
                        let depth = if d.contains(*node) {
                            std::iter::successors(Some(*node), |&n| d.flat_parent(n))
                                .take(d.len() + 1)
                                .count()
                        } else {
                            1
                        };
                        drop(d);
                        (i, measure(page, *node), depth)
                    })
                    .collect();
                let mut changed = Vec::new();
                page.try_with::<ResizeObserverObject, _>(observer, |o| {
                    for (index, sizes, depth) in measured {
                        let Some(target) = o.targets.get_mut(index) else {
                            continue;
                        };
                        let watched = match target.box_ {
                            web::ResizeObserverBoxOptions::BorderBox => sizes.border,
                            web::ResizeObserverBoxOptions::ContentBox => sizes.content,
                            web::ResizeObserverBoxOptions::DevicePixelContentBox => sizes.device,
                        };
                        if watched == target.last {
                            continue;
                        }
                        if depth <= delivered_depth {
                            skipped = true;
                            continue;
                        }
                        shallowest = shallowest.min(depth);
                        target.last = watched;
                        changed.push((target.node, sizes));
                    }
                });
                // Allocated once the observer is no longer borrowed.
                let entries: Vec<ObjectId> = changed
                    .into_iter()
                    .map(|(target, sizes)| page.alloc(ResizeObserverEntryObject { target, sizes }))
                    .collect();
                (callback, entries)
            };
            if entries.is_empty() {
                continue;
            }
            for entry in &entries {
                cx.pin(*entry);
            }
            cx.pin(observer);
            batches.push((observer, callback, entries));
        }
        if batches.is_empty() {
            if skipped {
                use crate::events::{Event, EventData};
                let mut error = Event::new("error", false, true, page.clock.peek());
                error.iface = InterfaceId::ErrorEvent;
                error.trusted = true;
                error.data = EventData::Error {
                    message: "ResizeObserver loop completed with undelivered notifications.".into(),
                    filename: String::new(),
                    lineno: 0,
                    colno: 0,
                    error: Value::Null,
                };
                let id = page.alloc(error);
                cx.pin(id);
                crate::events::dispatch(cx, catpaw_js::EventTargetRef::Window, id);
                cx.unpin(id);
                event_loop::request_frame(page);
            }
            break;
        }
        for (observer, callback, entries) in batches {
            let list = Value::Array(entries.iter().copied().map(Value::Object).collect());
            let this = Value::Object(observer);
            if let Err(e) = cx.script.call(&callback, &this, &[list, this.clone()]) {
                cx.report_exception(&e);
            }
            for entry in entries {
                cx.unpin(entry);
            }
            cx.unpin(observer);
        }
        delivered_depth = shallowest;
        rounds += 1;
        // Continue a pathological sequence of progressively deeper additions
        // on the next rendering opportunity.
        if rounds >= 128 {
            event_loop::request_frame(page);
            break;
        }
    }
}

fn observer<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&mut ResizeObserverObject) -> R,
) -> Fallible<R> {
    cx.page.with::<ResizeObserverObject, _>(this, f)
}

/// Keeps the page's list of observing observers in step with whether this
/// one has targets.
fn sync_observing(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
    let has_targets = observer(cx, this, |o| !o.targets.is_empty())?;
    let listed = cx.page.resize.observing.borrow().contains(&this);
    if has_targets && !listed {
        // An observer is kept alive by what it observes.
        cx.pin(this);
        cx.page.resize.observing.borrow_mut().push(this);
        event_loop::request_frame(cx.page);
    } else if !has_targets && listed {
        cx.page.resize.observing.borrow_mut().retain(|o| *o != this);
        cx.unpin(this);
    }
    Ok(())
}

impl web::ResizeObserverImpl for Web {
    fn constructor(cx: &mut Cx<'_>, callback: Callback) -> Fallible<ObjectId> {
        Ok(cx.page.alloc(ResizeObserverObject {
            callback,
            targets: Vec::new(),
        }))
    }

    fn observe(
        cx: &mut Cx<'_>,
        this: ObjectId,
        target: NodeId,
        options: web::ResizeObserverOptions,
    ) -> Fallible<()> {
        if !matches!(cx.dom().kind(target), NodeKind::Element(_)) {
            return Err(Exception::type_error("The target is not an element"));
        }
        // Observing a target again starts its observation over.
        observer(cx, this, |o| {
            o.targets.retain(|t| t.node != target);
            o.targets.push(Target {
                node: target,
                box_: options.box_,
                last: (-1.0, -1.0),
            });
        })?;
        sync_observing(cx, this)
    }

    fn unobserve(cx: &mut Cx<'_>, this: ObjectId, target: NodeId) -> Fallible<()> {
        observer(cx, this, |o| o.targets.retain(|t| t.node != target))?;
        sync_observing(cx, this)
    }

    fn disconnect(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        observer(cx, this, |o| o.targets.clear())?;
        sync_observing(cx, this)
    }
}

fn entry<R>(
    cx: &Cx<'_>,
    this: ObjectId,
    f: impl FnOnce(&ResizeObserverEntryObject) -> R,
) -> Fallible<R> {
    cx.page.with::<ResizeObserverEntryObject, _>(this, |e| f(e))
}

fn size_list(page: &PageState, (inline, block): (f32, f32)) -> Vec<ObjectId> {
    vec![page.alloc(ResizeObserverSizeObject { inline, block })]
}

impl web::ResizeObserverEntryImpl for Web {
    fn target(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<NodeId> {
        entry(cx, this, |e| e.target)
    }

    fn content_rect(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        let sizes = entry(cx, this, |e| e.sizes)?;
        Ok(cx.page.alloc(RectObject {
            iface: InterfaceId::DOMRectReadOnly,
            x: f64::from(sizes.content_x),
            y: f64::from(sizes.content_y),
            width: f64::from(sizes.physical.0),
            height: f64::from(sizes.physical.1),
        }))
    }

    fn border_box_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        let sizes = entry(cx, this, |e| e.sizes)?;
        Ok(size_list(cx.page, sizes.border))
    }

    fn content_box_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        let sizes = entry(cx, this, |e| e.sizes)?;
        Ok(size_list(cx.page, sizes.content))
    }

    fn device_pixel_content_box_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Vec<ObjectId>> {
        let sizes = entry(cx, this, |e| e.sizes)?;
        Ok(size_list(cx.page, sizes.device))
    }
}

impl web::ResizeObserverSizeImpl for Web {
    fn inline_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        cx.page
            .with::<ResizeObserverSizeObject, _>(this, |s| f64::from(s.inline))
    }

    fn block_size(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<f64> {
        cx.page
            .with::<ResizeObserverSizeObject, _>(this, |s| f64::from(s.block))
    }
}
