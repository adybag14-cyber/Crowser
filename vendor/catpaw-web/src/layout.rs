//! The page's layout: built from the current styles when something asks
//! for geometry, kept until a scroll position changes or the style sheets
//! or the document change in a way that shows (the arena's journal and
//! the style engine say which changes do).
//!
//! Boxes live in document coordinates; the CSSOM View answers in viewport
//! coordinates, which subtract the window's scroll position (except for
//! fixed boxes, which the layout already keeps viewport-relative).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Instant;

use catpaw_dom::QuirksMode;
use catpaw_dom::{Change, Dom, NodeId, NodeKind};
use catpaw_js::{EventTargetRef, ObjectId, PromiseRef, Value};
use catpaw_layout::snap::{SnapIntent, SnapTargets};
use catpaw_layout::{BoxId, BuildInput, LayoutTree, Rect, Viewport};
use catpaw_style::StyleEngine;
use std::rc::Rc;

use crate::generated::{self as web, InterfaceId};
use crate::page::{Cx, PageState};
use crate::{element, events, stylesheets};

struct GeometryCache {
    version: (u64, u64, u64),
    blocks: catpaw_layout::BlockGeometry,
}

/// The page's layout state.
#[derive(Default)]
pub(crate) struct Layouts {
    tree: RefCell<Option<LayoutTree>>,
    geometry: RefCell<Option<GeometryCache>>,
    containment: RefCell<catpaw_layout::ContainmentState>,
    measurement: RefCell<Option<(HashSet<NodeId>, LayoutTree)>>,
    revealing: Cell<Option<NodeId>>,
    visibility_listener: Cell<bool>,
    visibility_seen: Cell<Option<u64>>,
    visibility_reported: RefCell<HashMap<NodeId, bool>>,
    /// The DOM version, CSSOM edit count and scroll version the tree is
    /// known to be up to date with: it was built then, or nothing that
    /// changed since matters to it.
    current: Cell<Option<(u64, u64, u64)>>,
    /// Scroll positions of scroll containers other than the viewport.
    scroll_offsets: RefCell<HashMap<NodeId, (f32, f32)>>,
    /// Scroll snap targets by physical axis, keyed by scroll container.
    snapped: RefCell<HashMap<NodeId, SnapTargets>>,
    /// Last non-zero direction on each axis of a scroller.
    directions: RefCell<HashMap<NodeId, u8>>,
    pending_scroll: RefCell<HashSet<NodeId>>,
    smooth: RefCell<HashMap<NodeId, ScrollAnimation>>,
    /// Bumped whenever an element's scroll position changes.
    scroll_version: Cell<u64>,
    /// How many times a tree was built.
    builds: Cell<u64>,
}

pub(crate) fn animation_tick(page: &PageState) {
    page.layouts.geometry.borrow_mut().take();
    page.layouts.current.set(None);
}

/// Lets go of the layout kept for a document that is being replaced, so
/// that it does not stay alive while the next one loads.
pub(crate) fn release(page: &PageState) {
    *page.layouts.tree.borrow_mut() = None;
    page.layouts.measurement.borrow_mut().take();
    page.layouts.containment.replace(Default::default());
    page.layouts.visibility_reported.borrow_mut().clear();
    page.layouts.visibility_seen.set(None);
    page.layouts.snapped.borrow_mut().clear();
    page.layouts.directions.borrow_mut().clear();
    page.layouts.pending_scroll.borrow_mut().clear();
    page.layouts.smooth.borrow_mut().clear();
    page.layouts.geometry.borrow_mut().take();
    page.layouts.current.set(None);
}

/// Whether `CATPAW_RENDER_STATS` asks for each step of rendering work
/// (restyles, layouts, index rebuilds) to be logged to stderr with its
/// duration, for profiling.
fn stats_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CATPAW_RENDER_STATS").is_some_and(|v| v != "0"))
}

/// Logs a step of rendering work begun at `started`, when asked to.
pub(crate) fn log_step(what: &str, started: Instant) {
    crate::profile::record("render", what, started.elapsed(), 0);
    if stats_enabled() {
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        eprintln!("[render] {what} {ms:.2}ms");
    }
}

/// A counter style or other named rule can change generated content
/// without changing the computed properties of any individual element.
/// Keep the previous tree for reuse, but re-evaluate its layout inputs.
pub(crate) fn sheets_changed(page: &PageState) {
    page.layouts.geometry.borrow_mut().take();
    page.layouts.current.set(None);
}

pub(crate) fn invalidate_resources(page: &PageState) {
    page.layouts.geometry.borrow_mut().take();
    page.layouts.current.set(None);
    page.layouts.tree.borrow_mut().take();
}

/// Runs `f` with a layout that reflects the document as it is now. The
/// tree is built again only when something it shows may have changed:
/// a computed style, a rendered part of the tree or of its text, what
/// sizes a replaced element, a scroll position.
pub(crate) fn with_layout<R>(page: &PageState, f: impl FnOnce(&LayoutTree, &Dom) -> R) -> R {
    with_styled_layout(page, |tree, dom, _| f(tree, dom))
}

/// Inspect a single consistent layout and cascade without nested restyles.
pub(crate) fn with_styled_layout<R>(
    page: &PageState,
    f: impl FnOnce(&LayoutTree, &Dom, &mut StyleEngine) -> R,
) -> R {
    stylesheets::with_engine(page, |engine, dom| {
        update_layout(page, engine, dom);
        let tree = page.layouts.tree.borrow();
        f(tree.as_ref().expect("layout was just built"), dom, engine)
    })
}

/// Geometry access may force a single skipped branch. Keep the forced
/// tree out of the normal paint, hit testing and ResizeObserver paths.
pub(crate) fn with_measurement<R>(
    page: &PageState,
    node: NodeId,
    contents: bool,
    f: impl FnOnce(&LayoutTree, &Dom) -> R,
) -> R {
    stylesheets::with_engine(page, |engine, dom| {
        update_layout(page, engine, dom);
        let normal = page.layouts.tree.borrow();
        let tree = normal.as_ref().expect("layout was just built");
        if !dom.contains(node)
            || tree.skipped_ancestor(dom, node, contents).is_none()
            || dom.top_layer().iter().any(|&(top, _)| {
                top == node && tree.skipped_ancestor(dom, top, false) == Some(false)
            })
        {
            return f(tree, dom);
        }
        let mut state = page.layouts.containment.borrow().clone();
        state.force.extend(
            std::iter::successors(dom.flat_parent(node), |&n| dom.flat_parent(n)).take(dom.len()),
        );
        if contents {
            state.force.insert(node);
        }
        if let Some((forced, measured)) = &*page.layouts.measurement.borrow()
            && *forced == state.force
        {
            return f(measured, dom);
        }
        let fonts = crate::fonts::collection(page);
        let offsets = page.layouts.scroll_offsets.borrow();
        let input = BuildInput {
            dom,
            styles: engine,
            image_size: &|node| {
                if dom.is_html_element(node, "video") {
                    return crate::media_elements::video_size(page, node);
                }
                let (w, h, ready, _) = page.canvases.image_info(node);
                ready.then_some((w, h))
            },
            fonts: &fonts,
            viewport: viewport(page),
            window_scroll: window_scroll(page),
            scroll_offsets: &offsets,
        };
        let measured = LayoutTree::build_with_containment(input, None, &state);
        let output = f(&measured, dom);
        page.layouts
            .measurement
            .replace(Some((state.force, measured)));
        output
    })
}

pub(crate) fn watch_visibility(page: &PageState) {
    if !page.layouts.visibility_listener.replace(true) {
        page.layouts.visibility_seen.set(None);
        crate::event_loop::request_frame(page);
    }
}

pub(crate) fn request_visibility_frame(page: &PageState) {
    if page.layouts.visibility_listener.get()
        && page.layouts.visibility_seen.get() != Some(geometry_version(page))
    {
        crate::event_loop::request_frame(page);
    }
}

pub(crate) fn remember_before_observers(page: &PageState) {
    with_layout(page, |tree, dom| {
        tree.remember_intrinsic_sizes(dom, &mut page.layouts.containment.borrow_mut());
    })
}

pub(crate) fn focus_changed(page: &PageState) {
    if !page.layouts.containment.borrow().auto_skipped.is_empty() {
        page.layouts.geometry.borrow_mut().take();
        page.layouts.current.set(None)
    }
}

/// Last remembered dimensions are sampled at rendering opportunities,
/// never by a style read on a size-contained or offscreen subtree.
pub(crate) fn render_containment(cx: &mut Cx<'_>, scripted: bool) {
    let page = cx.page;
    let watching = page.layouts.visibility_listener.get();
    if !scripted && !watching && page.layouts.tree.borrow().is_none() {
        return;
    }
    // A successful block pass excludes size and visibility containment.
    if !watching && current_blocks(page) {
        return;
    }
    let new_states = with_layout(page, |tree, dom| {
        if scripted && !crate::resize_observer::has_observers(page) {
            tree.remember_intrinsic_sizes(dom, &mut page.layouts.containment.borrow_mut());
        }
        if watching {
            tree.auto_visibility(
                dom,
                page.layouts
                    .revealing
                    .get()
                    .or(page.document_state.borrow().focused),
            )
        } else {
            HashMap::new()
        }
    });
    if !watching {
        return;
    }
    page.layouts
        .visibility_seen
        .set(Some(geometry_version(page)));
    let mut changed: Vec<_> = new_states
        .iter()
        .filter(|(id, value)| page.layouts.visibility_reported.borrow().get(id) != Some(*value))
        .map(|(&id, &flag)| (id, flag))
        .collect();
    changed.sort_by_key(|(id, _)| *id);
    page.layouts.visibility_reported.replace(new_states);
    for (node, skipped) in changed {
        crate::event_loop::queue_task(page, "content visibility change", move |cx| {
            if !cx.dom().contains(node) || !cx.dom().is_connected(node) {
                return;
            }
            let e = events::create_event(cx.page, "contentvisibilityautostatechange", false, false);
            cx.pin(e);
            let _ = cx.page.with::<events::Event, _>(e, |data| {
                data.data = events::EventData::ContentVisibility(skipped)
            });
            events::dispatch(cx, EventTargetRef::Node(node), e);
            cx.unpin(e);
        })
    }
}

pub(crate) fn hidden_ancestor(page: &PageState, node: NodeId) -> bool {
    with_layout(page, |tree, dom| {
        tree.skipped_ancestor(dom, node, false) == Some(false)
    })
}

pub(crate) fn update_layout(page: &PageState, engine: &mut StyleEngine, dom: &Dom) {
    let stamp = (
        dom.version(),
        page.styles.edits.get(),
        page.layouts.scroll_version.get(),
    );
    let current = page.layouts.current.get();
    if current != Some(stamp) || page.layouts.tree.borrow().is_none() {
        page.layouts.geometry.borrow_mut().take();
        page.layouts.measurement.borrow_mut().take();
        stylesheets::restyle(engine, dom);
        let restyled = engine.take_restyled();
        let still_valid = match (current, page.layouts.tree.borrow().as_ref()) {
            (Some((since, _, scrolled)), Some(tree)) => {
                scrolled == stamp.2
                    && !restyled.full
                    && !restyled
                        .elements
                        .iter()
                        .any(|&el| shown(tree, engine, dom, el))
                    && !layout_affected(tree, engine, dom, since)
            }
            _ => false,
        };
        if !still_valid {
            let started = Instant::now();
            let fonts = crate::fonts::collection(page);
            let mut scroll_offsets = page.layouts.scroll_offsets.borrow_mut();
            let anchors = capture_anchors(page, dom, &restyled.elements, &scroll_offsets);
            // Outer containers can change nested ones. Iterate only while
            // the measured app-unit content sizes change, with a bound
            // for cyclic or pathologically deep layouts.
            for pass in 0..12 {
                let input = BuildInput {
                    dom,
                    styles: engine,
                    image_size: &|node| {
                        if dom.is_html_element(node, "video") {
                            return crate::media_elements::video_size(page, node);
                        }
                        let (w, h, ready, _) = page.canvases.image_info(node);
                        ready.then_some((w, h))
                    },
                    fonts: &fonts,
                    viewport: viewport(page),
                    window_scroll: window_scroll(page),
                    scroll_offsets: &scroll_offsets,
                };
                // What did not change is taken from the last tree.
                let mut previous = page.layouts.tree.borrow_mut().take();
                let mut reused_flow = false;
                let mut reused_style = false;
                if pass == 0
                    && !restyled.full
                    && let Some((since, edits, scroll)) = current
                    && edits == stamp.1
                    && scroll == stamp.2
                    && let Some(tree) = previous.as_mut()
                {
                    let state = page.layouts.containment.borrow();
                    reused_flow = tree.update_flow_text(&input, &state, since, &restyled.elements);
                    if !reused_flow {
                        reused_style =
                            tree.update_box_styles(&input, &state, since, &restyled.elements);
                    }
                }
                let mut tree = if reused_flow || reused_style {
                    previous.expect("updated live layout")
                } else {
                    LayoutTree::build_with_containment(
                        input,
                        previous,
                        &page.layouts.containment.borrow(),
                    )
                };
                if pass < 11 {
                    let states = tree.auto_visibility(
                        dom,
                        page.layouts
                            .revealing
                            .get()
                            .or(page.document_state.borrow().focused),
                    );
                    let skipped = states
                        .into_iter()
                        .filter_map(|(id, skip)| skip.then_some(id))
                        .collect::<HashSet<_>>();
                    if skipped != page.layouts.containment.borrow().auto_skipped {
                        page.layouts.containment.borrow_mut().auto_skipped = skipped;
                        *page.layouts.tree.borrow_mut() = Some(tree);
                        continue;
                    }
                }
                let mut changed = pass < 11
                    && engine.has_size_containers()
                    && engine.update_containers(|node| {
                        let rect = tree.content_box(tree.box_of(node)?);
                        Some((rect.width, rect.height))
                    });
                if !changed {
                    restore_anchors(page, dom, &mut tree, &mut scroll_offsets, &anchors);
                    resnap(page, dom, &mut tree, &mut scroll_offsets);
                    if pass < 11 && engine.has_size_containers() {
                        changed = engine.update_scroll_states(|node| {
                            scroll_state(Some(page), dom, &tree, &scroll_offsets, node)
                        });
                    }
                }
                let reused = tree.reused();
                *page.layouts.tree.borrow_mut() = Some(tree);
                page.layouts.builds.set(page.layouts.builds.get() + 1);
                log_step("layout", started);
                if stats_enabled() {
                    eprintln!(
                        "[render] layout-reuse text-shaped={} text-kept={} boxes-kept={} lines-kept={} flow-text={reused_flow} box-styles={reused_style} records-kept={}",
                        reused.reshaped,
                        reused.shaped,
                        reused.laid_out,
                        reused.kept_lines,
                        reused.kept_records
                    );
                }
                if !changed {
                    break;
                }
                stylesheets::restyle(engine, dom);
                engine.take_restyled();
            }
        }
        page.layouts.current.set(Some(stamp));
    }
    if let Some(frame) = crate::svg_motion::frame(page, dom)
        && let Some(tree) = page.layouts.tree.borrow_mut().as_mut()
    {
        tree.apply_svg_frame(dom, engine, &frame);
    }
}

/// Whether an element is shown in the tree, or would be now.
fn shown(tree: &LayoutTree, engine: &StyleEngine, dom: &Dom, el: NodeId) -> bool {
    tree.box_of(el).is_some()
        || tree.svg_owner(el).is_some()
        || tree.inline_style(el).is_some()
        || (dom.contains(el) && dom.is_connected(el) && !engine.is_display_none(dom, el))
}

/// Whether the changes to the document since it was at `since` can have
/// changed the tree, other than through the computed styles (which the
/// style engine reports): children or text of something rendered, or the
/// attributes a replaced element is sized by, or which children a shadow
/// root's slots take.
fn layout_affected(tree: &LayoutTree, engine: &StyleEngine, dom: &Dom, since: u64) -> bool {
    let Some(changes) = dom.changes_since(since) else {
        return true;
    };
    // Whether what is inside `node` may be rendered: an element not in a
    // `display: none` subtree, a document or a shadow root.
    let renders_content = |node: NodeId| match dom.kind(node) {
        NodeKind::Element(_) => !engine.is_display_none(dom, node),
        _ => true,
    };
    // A select is sized by the text of its options, which are not shown.
    let in_shown_select = |node: NodeId| {
        std::iter::once(node)
            .chain(dom.ancestors(node))
            .any(|a| dom.is_html_element(a, "select") && shown(tree, engine, dom, a))
    };
    changes.iter().any(|change| match *change {
        Change::Inserted { parent, .. }
        | Change::Removed { parent, .. }
        | Change::Moved { parent, .. } => {
            dom.contains(parent)
                && dom.is_connected(parent)
                && (renders_content(parent) || in_shown_select(parent))
        }
        Change::Data(node) => {
            if !dom.contains(node) || !dom.is_connected(node) {
                return false;
            }
            match dom.kind(node) {
                NodeKind::Text(_) => dom
                    .parent(node)
                    .is_some_and(|p| renders_content(p) || in_shown_select(p)),
                NodeKind::Element(el) => {
                    let slotting = el.shadow_root.is_some()
                        || dom.is_html_element(node, "slot")
                        || dom
                            .parent_element(node)
                            .and_then(|p| dom.element(p))
                            .is_some_and(|p| p.shadow_root.is_some());
                    // Table spans can change the geometry of *other* rows
                    // without changing a computed CSS property on this cell.
                    let table_track =
                        matches!(el.name.local.as_ref(), "td" | "th" | "col" | "colgroup");
                    tree.svg_owner(node).is_some()
                        || ((catpaw_layout::is_replaced(dom, node) || table_track)
                            && shown(tree, engine, dom, node))
                        || (slotting && renders_content(node))
                }
                // A document's URL or quirks mode (the latter restyles
                // everything), comments, doctypes: nothing rendered.
                _ => false,
            }
        }
        Change::Freed(_) => false,
    })
}

/// A number that changes whenever geometry may have: the document, the
/// style sheets, or a scroll position (an element's or the window's).
pub(crate) fn geometry_version(page: &PageState) -> u64 {
    let (sx, sy) = window_scroll(page);
    let mut hash = page.dom.borrow().version();
    for part in [
        page.styles.edits.get(),
        page.layouts.scroll_version.get(),
        u64::from(page.viewport_size().0),
        u64::from(page.viewport_size().1),
        u64::from(sx.to_bits()),
        u64::from(sy.to_bits()),
    ] {
        hash = hash.wrapping_mul(0x100_0000_01b3).wrapping_add(part);
    }
    hash
}

pub(crate) fn viewport(page: &PageState) -> Viewport {
    Viewport {
        width: page.viewport_size().0 as f32,
        height: page.viewport_size().1 as f32,
    }
}

/// The window's scroll position.
pub(crate) fn window_scroll(page: &PageState) -> (f32, f32) {
    let state = page.document_state.borrow();
    (state.scroll_x as f32, state.scroll_y as f32)
}

/// A document rectangle as the viewport sees it.
fn to_viewport(page: &PageState, rect: Rect, fixed: bool) -> Rect {
    if fixed {
        rect
    } else {
        let (sx, sy) = window_scroll(page);
        rect.translate(-sx, -sy)
    }
}

/// Whether the node is rendered inside a fixed box.
fn in_fixed(tree: &LayoutTree, node: NodeId) -> bool {
    tree.box_of(node)
        .and_then(|id| tree.fixed_ancestor(id))
        .is_some()
}

/// Inspect the live layout rather than inferring visibility from dimensions.
pub fn check_visibility(page: &PageState, node: NodeId, opacity: bool, visibility: bool) -> bool {
    visibility_with_auto(page, node, opacity, visibility, false)
}

pub fn visibility_with_auto(
    page: &PageState,
    node: NodeId,
    opacity: bool,
    visibility: bool,
    auto: bool,
) -> bool {
    // A list box paints options as part of the control. Those children
    // participate in visibility even without independent layout boxes.
    let list = {
        let dom = page.dom.borrow();
        (dom.is_html_element(node, "option") || dom.is_html_element(node, "optgroup"))
            .then(|| {
                dom.ancestors(node)
                    .find(|&n| dom.is_html_element(n, "select"))
                    .filter(|&owner| {
                        dom.attr(owner, "multiple").is_some()
                            || dom
                                .attr(owner, "size")
                                .and_then(catpaw_dom::parse_integer)
                                .is_some_and(|v| v > 1)
                    })
            })
            .flatten()
    };
    if let Some(owner) = list {
        if !stylesheets::with_styles(page, |engine, dom| {
            !engine.is_display_none(dom, node)
                && (!visibility || !engine.is_visibility_hidden(node))
        }) {
            return false;
        }
        return visibility_with_auto(page, owner, opacity, visibility, auto);
    }
    let skipped = with_layout(page, |tree, dom| tree.skipped_ancestor(dom, node, false));
    if skipped == Some(false) || auto && skipped == Some(true) {
        return false;
    }
    with_measurement(page, node, false, |tree, dom| {
        tree.check_visibility(dom, node, opacity, visibility)
    })
}

/// The rectangles of a node in viewport coordinates, one per fragment.
pub(crate) fn text_range_rects(page: &PageState, node: NodeId, start: u32, end: u32) -> Vec<Rect> {
    if let Some(rects) = with_frame_layout(page, node, |_, tree, dom, id| {
        tree.text_range_rects(dom, id, start, end)
    }) {
        return rects;
    }
    with_measurement(page, node, false, |tree, dom| {
        let fixed = in_fixed(tree, node);
        tree.text_range_rects(dom, node, start, end)
            .into_iter()
            .map(|r| to_viewport(page, r, fixed))
            .collect()
    })
}

/// A same-origin frame mirror lives in the parent arena but uses its
/// own document root and viewport. Build an inert copy for geometry and
/// CSS queries without running scripts or mutating either document.
pub(crate) fn with_frame_layout<R>(
    page: &PageState,
    node: NodeId,
    query: impl FnOnce(&mut StyleEngine, &LayoutTree, &Dom, NodeId) -> R,
) -> Option<R> {
    let document = page.dom.borrow().owner_document(node);
    let owner = page.frames.document_owner(document)?;
    if crate::frames::child_document(page, owner) != Some(document) {
        return None;
    }
    let viewport = with_layout(page, |tree, _| {
        let content = tree.content_box(tree.box_of(owner)?);
        Some(Viewport {
            width: content.width,
            height: content.height,
        })
    })?;
    let mut child = Dom::new();
    let root = child.document();
    let screen = crate::media::device(page);
    let mut device = screen.clone();
    device.viewport_width = viewport.width;
    device.viewport_height = viewport.height;
    let source = page.dom.borrow();
    let data = source.document_data_of(document)?.clone();
    if let Some(url) = data.url.as_ref() {
        device.base_url = url.clone();
    }
    *child.document_data_mut() = data;
    let mapped = crate::frames::copy_contents(&mut child, root, &source, document, Some(node));
    let mapped = if node == document { root } else { mapped? };
    let mut engine = StyleEngine::for_frame(&device, &screen);
    engine.set_quirks_mode(child.quirks_mode());
    for id in source.descendants(document) {
        if source.is_html_element(id, "style")
            && source.attr(id, "disabled").is_none()
            && source.attr(id, "media").is_none_or(|media| {
                media.trim().is_empty()
                    || catpaw_style::MediaQueryList::parse(media).matches_in_frame(&device, &screen)
            })
        {
            let text = crate::element::child_text_content(&source, id);
            engine.add_author_stylesheet(&text);
        }
    }
    drop(source);
    let fonts = crate::fonts::collection(page);
    if page.fonts.generation.get() != 0 {
        engine.set_fonts(&fonts, page.fonts.generation.get());
    }
    let mut pass = 0;
    let tree = loop {
        engine.restyle(&child);
        let tree = LayoutTree::build(BuildInput {
            dom: &child,
            styles: &engine,
            fonts: &fonts,
            image_size: &|_| None,
            viewport,
            window_scroll: (0., 0.),
            scroll_offsets: &HashMap::new(),
        });
        pass += 1;
        if pass >= 12
            || !engine.has_size_containers()
            || !engine.update_containers(|id| {
                let rect = tree.content_box(tree.box_of(id)?);
                Some((rect.width, rect.height))
            })
        {
            break tree;
        }
    };
    Some(query(&mut engine, &tree, &child, mapped))
}

fn current_blocks(page: &PageState) -> bool {
    if page.layouts.geometry.borrow().is_none() {
        return false;
    }
    stylesheets::with_engine(page, |_, dom| {
        let stamp = (
            dom.version(),
            page.styles.edits.get(),
            page.layouts.scroll_version.get(),
        );
        page.layouts
            .geometry
            .borrow()
            .as_ref()
            .is_some_and(|cache| cache.version == stamp)
    })
}

/// Only defer the first full layout. Once ink, fragments, scrolling or
/// positioning are observed, use the usual incremental tree. Do not drain
/// the style engine's journal or advance the full layout's version.
fn block_rect(page: &PageState, node: NodeId) -> Option<(Rect, NodeId, f32)> {
    if page.layouts.tree.borrow().is_some()
        || !page.layouts.scroll_offsets.borrow().is_empty()
        || window_scroll(page) != (0., 0.)
    {
        return None;
    }
    stylesheets::with_engine(page, |engine, dom| {
        let stamp = (
            dom.version(),
            page.styles.edits.get(),
            page.layouts.scroll_version.get(),
        );
        let mut cache = page.layouts.geometry.borrow_mut();
        if let Some(snapshot) = cache.as_ref()
            && snapshot.version == stamp
        {
            return snapshot.blocks.get(node);
        }
        *cache = None;
        stylesheets::restyle(engine, dom);
        let started = Instant::now();
        let blocks = catpaw_layout::BlockGeometry::measure(dom, engine, viewport(page).width)?;
        let result = blocks.get(node)?;
        log_step("block geometry", started);
        *cache = Some(GeometryCache {
            version: stamp,
            blocks,
        });
        Some(result)
    })
}

pub(crate) fn client_rects(page: &PageState, node: NodeId) -> Vec<Rect> {
    if let Some((rect, _, _)) = block_rect(page, node) {
        return vec![rect];
    }
    if let Some(rects) = with_frame_layout(page, node, |_, tree, dom, id| tree.node_rects(dom, id))
    {
        return rects;
    }
    with_measurement(page, node, false, |tree, dom| {
        let fixed = in_fixed(tree, node);
        tree.node_rects(dom, node)
            .into_iter()
            .map(|r| to_viewport(page, r, fixed))
            .collect()
    })
}

/// The bounding rectangle of a node in viewport coordinates; empty when it
/// is not rendered.
pub(crate) fn bounding_client_rect(page: &PageState, node: NodeId) -> Rect {
    client_rects(page, node)
        .into_iter()
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default()
}

/// The root element, body and quirks mode of the node's document.
fn document_parts(dom: &Dom, node: NodeId) -> (Option<NodeId>, Option<NodeId>, bool) {
    let document = dom.owner_document(node);
    let root = dom.child_elements(document).next();
    let body = root.and_then(|r| {
        dom.child_elements(r)
            .find(|e| dom.is_html_element(*e, "body"))
    });
    let quirks = dom
        .document_data_of(node)
        .is_some_and(|d| d.quirks_mode == QuirksMode::Quirks);
    (root, body, quirks)
}

/// Whether the element stands for the viewport in the CSSOM View sense:
/// the root element, or the body in quirks mode.
fn is_viewport_element(dom: &Dom, node: NodeId) -> bool {
    let (root, body, quirks) = document_parts(dom, node);
    Some(node) == root || (quirks && Some(node) == body)
}

/// The scroll geometry of the document: how far it extends and the
/// viewport it scrolls in.
fn document_scroll_size(page: &PageState, tree: &LayoutTree, dom: &Dom) -> (f32, f32) {
    let viewport = viewport(page);
    let mut width = viewport.width;
    let mut height = viewport.height;
    if let Some(root) = tree.root() {
        let metrics = tree.scroll_metrics(root);
        let rect = tree.border_box(root);
        // Positive trailing root margins contribute to the document
        // range, but negative margins cannot erase actual border overflow.
        let margin = tree.margin_box(root);
        width = width
            .max(metrics.scroll_width)
            .max(rect.right())
            .max(margin.right());
        height = height
            .max(metrics.scroll_height)
            .max(rect.bottom())
            .max(margin.bottom());
        // Absolute descendants positioned against the initial containing
        // block are placed separately from the root's layout children.
        // Fixed descendants do not increase the document scroll range.
        for &id in tree.viewport_positioned() {
            if tree.fixed_ancestor(id).is_some() {
                continue;
            }
            let rect = tree.border_box(id);
            let visual = tree.visual_rect(id, rect);
            let (clip_x, clip_y) = tree.clip_axes(id);
            width = width.max(rect.right()).max(visual.right());
            height = height.max(rect.bottom()).max(visual.bottom());
            if !clip_x || !clip_y {
                let m = tree.scroll_metrics(id);
                if !clip_x {
                    width = width.max(m.client.x + m.scroll_width);
                }
                if !clip_y {
                    height = height.max(m.client.y + m.scroll_height);
                }
            }
        }
        // The body's margins count towards the document's extent.
        let (_, body, _) = document_parts(
            dom,
            tree.root()
                .and_then(|r| tree.get(r).node)
                .unwrap_or(dom.document()),
        );
        if let Some(body) = body
            && let Some(id) = tree.box_of(body)
        {
            let b = tree.border_box(id);
            let m = tree.scroll_metrics(id);
            height = height.max(b.bottom().max(b.y + m.scroll_height));
            width = width.max(b.right().max(b.x + m.scroll_width));
        }
    }
    (width, height)
}

/// The deferred border box is also the content box, independent of
/// box-sizing. More complicated cases need the fully resolved value.
pub(crate) fn used_size(page: &PageState, node: NodeId) -> Option<(f32, f32)> {
    if let Some((rect, _, _)) = block_rect(page, node) {
        return Some((rect.width, rect.height));
    }
    with_measurement(page, node, false, |tree, _| {
        Some(tree.used_size(tree.box_of(node)?))
    })
}

/// `clientWidth`/`clientHeight`, `clientTop`/`clientLeft`.
pub(crate) fn client_box(page: &PageState, node: NodeId) -> Rect {
    if let Some((rect, _, _)) = block_rect(page, node) {
        // Block geometry requires zero borders, padding and no scrollbar.
        return Rect::new(0., 0., rect.width, rect.height);
    }
    with_measurement(page, node, false, |tree, dom| {
        if is_viewport_element(dom, node) {
            let v = viewport(page);
            return Rect::new(0.0, 0.0, v.width, v.height);
        }
        match tree.box_of(node) {
            Some(id) => {
                let metrics = tree.scroll_metrics(id);
                let border = tree.border_box(id);
                Rect::new(
                    metrics.client.x - border.x,
                    metrics.client.y - border.y,
                    metrics.client.width,
                    metrics.client.height,
                )
            }
            None => Rect::default(),
        }
    })
}

/// `scrollWidth`/`scrollHeight`.
pub(crate) fn scroll_size(page: &PageState, node: NodeId) -> (f32, f32) {
    with_measurement(page, node, true, |tree, dom| {
        if is_viewport_element(dom, node) {
            return document_scroll_size(page, tree, dom);
        }
        match tree.box_of(node) {
            Some(id) => {
                let m = tree.scroll_metrics(id);
                let spill = tree.legend_spill(id);
                (
                    (m.scroll_width - spill.0).max(0.),
                    (m.scroll_height - spill.1).max(0.),
                )
            }
            None => (0.0, 0.0),
        }
    })
}

/// Whether an element scrolls its content up and down (a scroll container
/// with more content than room).
pub(crate) fn scrolls_vertically(page: &PageState, node: NodeId) -> bool {
    with_layout(page, |tree, dom| {
        !is_viewport_element(dom, node)
            && tree.box_of(node).is_some_and(|id| {
                let m = tree.scroll_metrics(id);
                tree.is_scroll_container(id) && m.scroll_height > m.client.height + 0.5
            })
    })
}

/// Copy only the DOM scroll positions needed when constructing the
/// independent screenshot tree.
pub fn capture_scroll_offsets(page: &PageState) -> HashMap<NodeId, (f32, f32)> {
    page.layouts.scroll_offsets.borrow().clone()
}

/// `scrollLeft`/`scrollTop`.
pub(crate) fn scroll_position(page: &PageState, node: NodeId) -> (f32, f32) {
    let is_viewport = with_layout(page, |_, dom| is_viewport_element(dom, node));
    if is_viewport {
        return window_scroll(page);
    }
    page.layouts
        .scroll_offsets
        .borrow()
        .get(&node)
        .copied()
        .unwrap_or((0.0, 0.0))
}

/// Viewport and element scrollports share snapping but have different
/// coordinate systems. Root boxes are laid out in document coordinates.
fn port_and_limits(
    page: &PageState,
    dom: &Dom,
    tree: &LayoutTree,
    id: BoxId,
) -> (Rect, (f32, f32)) {
    let (port, (width, height)) = if tree.root() == Some(id) {
        let current = window_scroll(page);
        let view = viewport(page);
        (
            Rect::new(current.0, current.1, view.width, view.height),
            document_scroll_size(page, tree, dom),
        )
    } else {
        let m = tree.scroll_metrics(id);
        (m.client, (m.scroll_width, m.scroll_height))
    };
    (
        port,
        (
            (width - port.width).round().max(0.),
            (height - port.height).round().max(0.),
        ),
    )
}

/// Snapshot after layout and snap selection. Each bit corresponds to
/// left, right, top or bottom. Stylo maps logical axes per container.
pub fn scroll_state(
    page: Option<&PageState>,
    dom: &Dom,
    tree: &LayoutTree,
    offsets: &HashMap<NodeId, (f32, f32)>,
    node: NodeId,
) -> [u8; 4] {
    let Some(id) = tree.box_of(node) else {
        return [0; 4];
    };
    let root = tree.root() == Some(id);
    let mut scrollable = 0;
    // When root overflow is visible the body's overflow is propagated
    // to the viewport. Its own box has no separate scrolling mechanism.
    let propagated = dom.is_html_element(node, "body")
        && tree
            .root()
            .is_some_and(|r| tree.clip_axes(r) == (false, false));
    if root || (!propagated && tree.is_scroll_container(id)) {
        let max = if let Some(page) = page {
            port_and_limits(page, dom, tree, id).1
        } else {
            let m = tree.scroll_metrics(id);
            let (w, h) = if root {
                (tree.viewport().width, tree.viewport().height)
            } else {
                (m.client.width, m.client.height)
            };
            ((m.scroll_width - w).max(0.), (m.scroll_height - h).max(0.))
        };
        let pos = if root {
            page.map(window_scroll).unwrap_or_default()
        } else {
            offsets.get(&node).copied().unwrap_or_default()
        };
        if pos.0 > 0.01 {
            scrollable |= 1;
        }
        if pos.0 < max.0 - 0.01 {
            scrollable |= 2;
        }
        if pos.1 > 0.01 {
            scrollable |= 4;
        }
        if pos.1 < max.1 - 0.01 {
            scrollable |= 8;
        }
    }
    let scrolled = page
        .and_then(|p| p.layouts.directions.borrow().get(&node).copied())
        .unwrap_or(0);
    let mut snapped = 0;
    let mut apply = |target: SnapTargets| {
        if target[0] == Some(node) {
            snapped |= 3;
        }
        if target[1] == Some(node) {
            snapped |= 12;
        }
    };
    if let Some(page) = page {
        for &target in page.layouts.snapped.borrow().values() {
            apply(target);
        }
    } else {
        for &container in tree.snap_containers() {
            let m = tree.scroll_metrics(container);
            let port = if tree.root() == Some(container) {
                Rect::new(0., 0., tree.viewport().width, tree.viewport().height)
            } else {
                m.client
            };
            let max = (
                (m.scroll_width - port.width).max(0.),
                (m.scroll_height - port.height).max(0.),
            );
            let (_, targets) = tree.snap_position(
                container,
                port,
                (0., 0.),
                (0., 0.),
                max,
                SnapIntent::Layout([None, None]),
            );
            apply(targets);
        }
    }
    [scrollable, scrolled, tree.stuck_edges(id), snapped]
}

fn scroll_event(page: &PageState, node: NodeId, document: bool) {
    // Combine immediate setters on the same scroller. A handler that
    // scrolls again schedules its own delivery before the final scrollend.
    if !page.layouts.pending_scroll.borrow_mut().insert(node) {
        return;
    }
    crate::event_loop::queue_task(page, "scroll event", move |cx| {
        if !cx.page.layouts.pending_scroll.borrow_mut().remove(&node) || !cx.dom().contains(node) {
            return;
        }
        events::fire(cx, EventTargetRef::Node(node), "scroll", document, false);
        if !cx.page.layouts.pending_scroll.borrow().contains(&node)
            && !cx.page.layouts.smooth.borrow().contains_key(&node)
            && cx.dom().contains(node)
        {
            events::fire(cx, EventTargetRef::Node(node), "scrollend", document, false);
        }
    });
}

/// Reflow starts with the scroll positions displayed immediately before
/// the mutation. Retain stable node IDs, never layout boxes from an older
/// generation. Recompute the choice after each explicit scroll.
struct PreviousScroll {
    element: Option<NodeId>,
    anchor: Option<catpaw_layout::anchor::ScrollAnchor>,
    flow: Vec<(NodeId, bool)>,
}

fn out_of_flow(tree: &LayoutTree, node: NodeId) -> Option<bool> {
    use catpaw_layout::Positioning;
    Some(matches!(
        tree.get(tree.box_of(node)?).positioning,
        Positioning::Absolute | Positioning::Fixed
    ))
}

fn capture_anchors(
    page: &PageState,
    dom: &Dom,
    restyled: &[NodeId],
    offsets: &HashMap<NodeId, (f32, f32)>,
) -> Vec<PreviousScroll> {
    let current = window_scroll(page);
    if current == (0., 0.) && offsets.is_empty() {
        return Vec::new();
    }
    let saved = page.layouts.tree.borrow();
    let Some(tree) = saved.as_ref() else {
        return Vec::new();
    };
    let mut anchors = Vec::new();
    let mut capture = |element: Option<NodeId>, id: BoxId, pos: (f32, f32), port: Rect| {
        if pos == (0., 0.) {
            return;
        }
        let vertical = tree.scroll_region(id, port).1;
        let block = if vertical { pos.0 } else { pos.1 };
        let anchor = if block == 0. || tree.snap_containers().contains(&id) {
            None
        } else {
            tree.scroll_anchor(dom, id, port, page.document_state.borrow().focused)
        };
        let mut flow = Vec::new();
        if anchor.is_some() {
            for &node in restyled {
                if !dom.contains(node)
                    || element.is_some_and(|el| !dom.ancestors(node).any(|a| a == el))
                {
                    continue;
                }
                if let Some(old) = out_of_flow(tree, node) {
                    flow.push((node, old));
                }
            }
        }
        anchors.push(PreviousScroll {
            element,
            anchor,
            flow,
        });
    };
    if let Some(id) = tree.root() {
        let view = viewport(page);
        capture(
            None,
            id,
            current,
            Rect::new(current.0, current.1, view.width, view.height),
        );
    }
    for (&node, &pos) in offsets {
        if let Some(id) = tree.box_of(node) {
            capture(Some(node), id, pos, tree.padding_box(id));
        }
    }
    anchors
}

/// Compensate visible content movement and clamp positions after a
/// scroll range shrinks. Scroll snap re-selection runs afterwards.
fn restore_anchors(
    page: &PageState,
    dom: &Dom,
    tree: &mut LayoutTree,
    offsets: &mut HashMap<NodeId, (f32, f32)>,
    anchors: &[PreviousScroll],
) {
    let mut changed = false;
    for saved in anchors {
        let (id, current) = match saved.element {
            Some(node) => {
                let Some(id) = tree.box_of(node).filter(|&id| tree.is_scroll_container(id)) else {
                    changed |= offsets.remove(&node).is_some();
                    continue;
                };
                (id, offsets.get(&node).copied().unwrap_or_default())
            }
            None => {
                let Some(id) = tree.root() else { continue };
                (id, window_scroll(page))
            }
        };
        let (port, max) = port_and_limits(page, dom, tree, id);
        let delta = saved
            .anchor
            .as_ref()
            .filter(|_| {
                !saved
                    .flow
                    .iter()
                    .any(|&(node, old)| out_of_flow(tree, node).is_some_and(|new| new != old))
            })
            .map(|anchor| tree.anchor_delta(dom, id, port, anchor))
            .unwrap_or_default();
        let next = tree.clamp_scroll(id, (current.0 + delta.0, current.1 + delta.1), max);
        if next == current {
            continue;
        }
        changed = true;
        if let Some(node) = saved.element {
            offsets.insert(node, next);
        } else {
            let mut state = page.document_state.borrow_mut();
            state.scroll_x = f64::from(next.0);
            state.scroll_y = f64::from(next.1);
        }
        scroll_event(
            page,
            saved.element.unwrap_or_else(|| dom.document()),
            saved.element.is_none(),
        );
    }
    if changed {
        tree.replace_scrolls(window_scroll(page), offsets);
    }
}

/// An outstanding scroll can be observed by a listener without any
/// explicit geometry read. Update a scrolled document at rendering time.
pub(crate) fn record_position_options(page: &PageState) {
    with_layout(page, |_, _| ());
    if let Some(tree) = page.layouts.tree.borrow_mut().as_mut() {
        tree.record_position_options();
    }
}

pub(crate) fn flush_scrolls(page: &PageState) {
    if window_scroll(page) != (0., 0.)
        || !page.layouts.scroll_offsets.borrow().is_empty()
        || !page.layouts.snapped.borrow().is_empty()
    {
        with_layout(page, |_, _| ());
    }
}

/// Re-select on initial layout, style changes and content shifts, preserving
/// the selected elements across changes to the layout tree's box IDs.
fn resnap(
    page: &PageState,
    dom: &Dom,
    tree: &mut LayoutTree,
    offsets: &mut HashMap<NodeId, (f32, f32)>,
) {
    let mut snapped = page.layouts.snapped.borrow_mut();
    if tree.snap_containers().is_empty() {
        snapped.clear();
        return;
    }
    let old = std::mem::take(&mut *snapped);
    let mut changed = false;
    for &id in tree.snap_containers() {
        let Some(node) = tree.get(id).node else {
            continue;
        };
        let root = Some(id) == tree.root();
        if !root && !tree.is_scroll_container(id) {
            continue;
        }
        let current = if root {
            window_scroll(page)
        } else {
            offsets.get(&node).copied().unwrap_or_default()
        };
        let (port, max) = port_and_limits(page, dom, tree, id);
        let intent = SnapIntent::Layout(old.get(&node).copied().unwrap_or_default());
        let (target, targets) = tree.snap_position(id, port, current, current, max, intent);
        snapped.insert(node, targets);
        if target == current {
            continue;
        }
        changed = true;
        if root {
            let mut state = page.document_state.borrow_mut();
            state.scroll_x = f64::from(target.0);
            state.scroll_y = f64::from(target.1);
        } else {
            offsets.insert(node, target);
        }
        scroll_event(page, if root { dom.document() } else { node }, root);
    }
    if changed {
        tree.replace_scrolls(window_scroll(page), offsets);
    }
}

// One scrollIntoView operation can move several independent scrollports.
// Resolve its promise exactly once, after every member finishes or aborts.
struct ScrollGroup {
    promise: PromiseRef,
    pending: Cell<usize>,
    interrupted: Cell<bool>,
}
impl ScrollGroup {
    fn new(cx: &mut Cx<'_>) -> Rc<Self> {
        Rc::new(Self {
            promise: cx.script.new_promise(),
            pending: Cell::new(1),
            interrupted: Cell::new(false),
        })
    }
    fn complete(&self, cx: &mut Cx<'_>, aborted: bool) {
        self.interrupted.set(self.interrupted.get() || aborted);
        self.pending.set(self.pending.get() - 1);
        if self.pending.get() == 0 {
            cx.script.resolve_promise(
                &self.promise,
                Value::Record(vec![(
                    "interrupted".to_string(),
                    Value::Bool(self.interrupted.get()),
                )]),
            );
        }
    }
}

struct ScrollAnimation {
    viewport: bool,
    from: (f32, f32),
    to: (f32, f32),
    start: f64,
    duration: f64,
    group: Option<Rc<ScrollGroup>>,
}

fn apply_scroll(page: &PageState, node: NodeId, root: bool, target: (f32, f32)) {
    if root {
        let mut state = page.document_state.borrow_mut();
        state.scroll_x = f64::from(target.0);
        state.scroll_y = f64::from(target.1);
    } else {
        page.layouts
            .scroll_offsets
            .borrow_mut()
            .insert(node, target);
    }
    if let Some(tree) = page.layouts.tree.borrow_mut().as_mut() {
        tree.replace_scrolls(window_scroll(page), &page.layouts.scroll_offsets.borrow());
    }
    page.layouts
        .scroll_version
        .set(page.layouts.scroll_version.get() + 1);
    crate::event_loop::scroll_timeline_changed(page);
    scroll_event(page, node, root);
}

pub(crate) fn advance_scrolls(cx: &mut Cx<'_>) {
    let page = cx.page;
    let now = page.clock.peek();
    let motions = std::mem::take(&mut *page.layouts.smooth.borrow_mut());
    for (node, motion) in motions {
        let cancelled = !motion.viewport && !page.dom.borrow().is_connected(node);
        let t = ((now - motion.start) / motion.duration).clamp(0., 1.) as f32;
        if !cancelled {
            let progress = t * t * (3. - 2. * t);
            let at = |a: f32, b: f32| if t >= 1. { b } else { a + progress * (b - a) };
            apply_scroll(
                page,
                node,
                motion.viewport,
                (
                    at(motion.from.0, motion.to.0),
                    at(motion.from.1, motion.to.1),
                ),
            );
        }
        if !cancelled && t < 1. {
            page.layouts.smooth.borrow_mut().insert(node, motion);
        } else if let Some(group) = motion.group {
            group.complete(cx, cancelled);
        }
    }
    if !page.layouts.smooth.borrow().is_empty() {
        crate::event_loop::request_frame(page);
    }
}

fn move_scroll(cx: &mut Cx<'_>, element: Option<NodeId>, goal: (f32, f32), intent: SnapIntent) {
    start_scroll(cx, element, goal, intent, web::ScrollBehavior::Auto, None);
}

pub(crate) fn scroll_request(
    cx: &mut Cx<'_>,
    element: Option<NodeId>,
    mut coords: (f32, f32),
    relative: bool,
    behavior: web::ScrollBehavior,
) -> PromiseRef {
    let group = ScrollGroup::new(cx);
    if relative {
        let (x, y) = element.map_or_else(
            || viewport_position(cx.page),
            |n| scroll_position(cx.page, n),
        );
        coords.0 += x;
        coords.1 += y;
    }
    start_scroll(
        cx,
        element,
        coords,
        if relative {
            SnapIntent::By
        } else {
            SnapIntent::To
        },
        behavior,
        Some(&group),
    );
    group.complete(cx, false);
    group.promise.clone()
}

fn start_scroll(
    cx: &mut Cx<'_>,
    element: Option<NodeId>,
    goal: (f32, f32),
    intent: SnapIntent,
    behavior: web::ScrollBehavior,
    group: Option<&Rc<ScrollGroup>>,
) -> (f32, f32) {
    let page = cx.page;
    let document = page.dom.borrow().document();
    let moved = with_measurement(page, element.unwrap_or(document), true, |tree, dom| {
        let id = match element {
            Some(el) if !is_viewport_element(dom, el) => {
                let id = tree.box_of(el)?;
                if !tree.is_scroll_container(id) {
                    return None;
                }
                id
            }
            _ => tree.root()?,
        };
        let node = tree.get(id).node?;
        let root = tree.root() == Some(id);
        let previous = if root {
            window_scroll(page)
        } else {
            page.layouts
                .scroll_offsets
                .borrow()
                .get(&node)
                .copied()
                .unwrap_or_default()
        };
        let (port, max) = port_and_limits(page, dom, tree, id);
        let (target, targets) = tree.snap_position(id, port, previous, goal, max, intent);
        if targets != [None, None] {
            page.layouts.snapped.borrow_mut().insert(node, targets);
        } else {
            page.layouts.snapped.borrow_mut().remove(&node);
        }
        // Only a relative scroll expresses a scrolling direction. Absolute
        // destinations such as scrollTop must preserve the last gesture.
        if matches!(intent, SnapIntent::By) {
            let mut directions = page.layouts.directions.borrow_mut();
            let flags = directions.entry(node).or_default();
            if target.0 != previous.0 {
                *flags = (*flags & !3) | if target.0 > previous.0 { 2 } else { 1 };
            }
            if target.1 != previous.1 {
                *flags = (*flags & !12) | if target.1 > previous.1 { 8 } else { 4 };
            }
        }
        let smooth = match behavior {
            web::ScrollBehavior::Instant => false,
            web::ScrollBehavior::Smooth => true,
            web::ScrollBehavior::Auto => tree.smooth_scroll(id),
        };
        Some((
            if root { dom.document() } else { node },
            root,
            previous,
            target,
            smooth,
        ))
    });
    let Some((node, root, previous, target, smooth)) = moved else {
        return (0., 0.);
    };
    let old = page.layouts.smooth.borrow_mut().remove(&node);
    if let Some(old) = old
        && let Some(group) = old.group
    {
        group.complete(cx, true);
    }
    if previous == target {
        return (0., 0.);
    }
    if !smooth {
        apply_scroll(page, node, root, target);
        return (0., 0.);
    }
    if let Some(group) = group {
        group.pending.set(group.pending.get() + 1);
    }
    let distance = (target.0 - previous.0).hypot(target.1 - previous.1);
    let duration = f64::from((120. + distance.sqrt() * 5.).min(480.));
    page.layouts.smooth.borrow_mut().insert(
        node,
        ScrollAnimation {
            viewport: root,
            from: previous,
            to: target,
            start: page.clock.peek(),
            duration,
            group: group.cloned(),
        },
    );
    crate::event_loop::request_frame(page);
    (target.0 - previous.0, target.1 - previous.1)
}

pub(crate) fn restore_viewport(cx: &mut Cx<'_>, position: (f32, f32)) {
    move_scroll(cx, None, position, SnapIntent::To)
}

pub(crate) fn scroll_element_to(cx: &mut Cx<'_>, node: NodeId, x: f32, y: f32) {
    move_scroll(cx, Some(node), (x, y), SnapIntent::To)
}

pub(crate) fn scroll_relative(cx: &mut Cx<'_>, element: Option<NodeId>, dx: f32, dy: f32) {
    let (x, y) = match element {
        Some(node) => scroll_position(cx.page, node),
        None => viewport_position(cx.page),
    };
    move_scroll(cx, element, (x + dx, y + dy), SnapIntent::By)
}

pub(crate) fn viewport_position(page: &PageState) -> (f32, f32) {
    with_layout(page, |_, _| window_scroll(page))
}

/// Scroll each enclosing scrollport from innermost to outermost.
pub(crate) fn scroll_into_view(
    cx: &mut Cx<'_>,
    node: NodeId,
    block: web::ScrollLogicalPosition,
    inline: web::ScrollLogicalPosition,
) {
    reveal(
        cx,
        node,
        block,
        inline,
        false,
        false,
        web::ScrollBehavior::Auto,
        None,
    );
}

pub(crate) fn scroll_to_target(
    cx: &mut Cx<'_>,
    node: NodeId,
    block: web::ScrollLogicalPosition,
    inline: web::ScrollLogicalPosition,
    nearest_only: bool,
    behavior: web::ScrollBehavior,
) -> PromiseRef {
    let group = ScrollGroup::new(cx);
    reveal(
        cx,
        node,
        block,
        inline,
        nearest_only,
        false,
        behavior,
        Some(&group),
    );
    group.complete(cx, false);
    group.promise.clone()
}

pub(crate) fn scroll_for_focus(cx: &mut Cx<'_>, node: NodeId) {
    use web::ScrollLogicalPosition::Nearest;
    reveal(
        cx,
        node,
        Nearest,
        Nearest,
        false,
        true,
        web::ScrollBehavior::Auto,
        None,
    );
}

fn reveal(
    cx: &mut Cx<'_>,
    node: NodeId,
    block: web::ScrollLogicalPosition,
    inline: web::ScrollLogicalPosition,
    nearest_only: bool,
    focus: bool,
    behavior: web::ScrollBehavior,
    group: Option<&Rc<ScrollGroup>>,
) {
    use web::ScrollLogicalPosition as Align;
    let page = cx.page;
    // An auto-skipped subtree participates in scrolling to one of
    // its descendants. Open the entire ancestor path before clamping
    // the scroll offset so the document's full extent is available.
    let blocked = with_layout(page, |tree, dom| tree.skipped_ancestor(dom, node, false));
    // A geometry query can measure a hidden subtree. It must not make
    // that subtree a scrolling target.
    if blocked == Some(false) {
        return;
    }
    let unlock = blocked == Some(true);
    let previous = page.layouts.revealing.get();
    if unlock {
        page.layouts.revealing.set(Some(node));
        page.layouts.geometry.borrow_mut().take();
        page.layouts.current.set(None);
    }
    let containers = with_measurement(page, node, false, |tree, dom| {
        dom.ancestors(node)
            .filter(|a| {
                tree.box_of(*a)
                    .is_some_and(|id| tree.is_scroll_container(id) && !is_viewport_element(dom, *a))
            })
            .map(Some)
            .chain(std::iter::once(None))
            .collect::<Vec<_>>()
    });
    fn aligned(
        position: Align,
        start: f32,
        size: f32,
        view: f32,
        extent: f32,
        reverse: bool,
    ) -> f32 {
        let left = start - view;
        let right = left + size - extent;
        match position {
            Align::Start if reverse => right,
            Align::End if reverse => left,
            Align::Start => left,
            Align::End => right,
            Align::Center => (left + right) * 0.5,
            Align::Nearest if (left < 0. && right < 0.) || (left > 0. && right > 0.) => {
                if left.abs() < right.abs() {
                    left
                } else {
                    right
                }
            }
            Align::Nearest => 0.,
        }
    }
    let mut pending = (0., 0.);
    for container in containers {
        // Remeasure after clamping each inner scroll. An outer container
        // must use the actual displacement, including any sticky offset.
        let movement = with_measurement(page, node, false, |tree, dom| {
            let bounds = tree
                .bounding_rect(dom, node)?
                .translate(-pending.0, -pending.1);
            let target = tree.scroll_target(node, bounds);
            let (id, port, current) = match container {
                Some(el) => {
                    let id = tree.box_of(el)?;
                    let current = page
                        .layouts
                        .scroll_offsets
                        .borrow()
                        .get(&el)
                        .copied()
                        .unwrap_or_default();
                    (id, tree.scroll_metrics(id).client, current)
                }
                None => {
                    if tree
                        .box_of(node)
                        .and_then(|id| tree.fixed_ancestor(id))
                        .is_some()
                    {
                        return None;
                    }
                    let current = window_scroll(page);
                    let view = viewport(page);
                    (
                        tree.root()?,
                        Rect::new(current.0, current.1, view.width, view.height),
                        current,
                    )
                }
            };
            let (view, vertical, rl, rtl) = tree.scroll_region(id, port);
            if focus {
                // A partly visible inline target can remain where it is.
                // Reveal its block extent and center fully hidden targets.
                let focus_delta = |offset: f32,
                                   size: f32,
                                   start: f32,
                                   end: f32,
                                   view: f32,
                                   extent: f32,
                                   inline: bool| {
                    if end <= view || start >= view + extent {
                        aligned(Align::Center, offset, size, view, extent, false)
                    } else if inline {
                        0.
                    } else {
                        aligned(Align::Nearest, offset, size, view, extent, false)
                    }
                };
                let dx = focus_delta(
                    target.x,
                    target.width,
                    bounds.x,
                    bounds.right(),
                    view.x,
                    view.width,
                    !vertical,
                );
                let dy = focus_delta(
                    target.y,
                    target.height,
                    bounds.y,
                    bounds.bottom(),
                    view.y,
                    view.height,
                    vertical,
                );
                return Some(((current.0 + dx).round(), (current.1 + dy).round()));
            }
            let (x, y, reverse_x, reverse_y) = if vertical {
                (block, inline, rl, rtl)
            } else {
                (inline, block, rtl, false)
            };
            Some((
                current.0 + aligned(x, target.x, target.width, view.x, view.width, reverse_x),
                current.1 + aligned(y, target.y, target.height, view.y, view.height, reverse_y),
            ))
        });
        let Some((x, y)) = movement else { break };
        let intent = if focus {
            SnapIntent::Focus(node)
        } else {
            SnapIntent::Into(node)
        };
        let delta = start_scroll(cx, container, (x, y), intent, behavior, group);
        pending.0 += delta.0;
        pending.1 += delta.1;
        if nearest_only {
            break;
        }
    }
    if unlock {
        page.layouts.revealing.set(previous);
        page.layouts.geometry.borrow_mut().take();
        page.layouts.current.set(None);
    }
}

/// `offsetParent`, `offsetTop`, `offsetLeft`, `offsetWidth`, `offsetHeight`.
pub(crate) struct Offsets {
    pub parent: Option<NodeId>,
    pub top: f32,
    pub left: f32,
    pub width: f32,
    pub height: f32,
}

pub(crate) fn offsets(page: &PageState, node: NodeId) -> Offsets {
    if let Some((r, parent, origin)) = block_rect(page, node) {
        return Offsets {
            parent: Some(parent),
            top: r.y - origin,
            left: r.x,
            width: r.width,
            height: r.height,
        };
    }
    with_measurement(page, node, false, |tree, dom| {
        let mut fragments = tree
            .box_of(node)
            .map(|id| tree.offset_rects(id))
            .unwrap_or_default()
            .into_iter();
        let Some(rect) = fragments.next().or_else(|| tree.bounding_rect(dom, node)) else {
            return Offsets {
                parent: None,
                top: 0.0,
                left: 0.0,
                width: 0.0,
                height: 0.0,
            };
        };
        let bounds = fragments.fold(rect, |a, b| a.union(&b));
        let parent = tree.offset_parent(dom, node);
        let (_, body, _) = document_parts(dom, node);
        // Against the body, offsets are measured from the initial
        // containing block rather than the body's padding edge.
        let (origin_x, origin_y) = parent
            .filter(|p| Some(*p) != body)
            .and_then(|p| tree.box_of(p))
            .map(|id| {
                let padding = tree.padding_box(id);
                (padding.x, padding.y)
            })
            .unwrap_or((0.0, 0.0));
        let scroll = tree.offset_scroll(node, parent);
        Offsets {
            parent,
            top: rect.y - origin_y + scroll.1,
            left: rect.x - origin_x + scroll.0,
            width: bounds.width,
            height: bounds.height,
        }
    })
}

/// A text control's value is outside the DOM text tree. Use the same
/// shaping and wrap width as the control painter for its insertion point.
fn control_offset(
    tree: &LayoutTree,
    dom: &Dom,
    el: NodeId,
    text: &str,
    x: f32,
    y: f32,
) -> Option<u32> {
    let id = tree.box_of(el)?;
    let area = tree.content_box(id);
    let style = &tree.get(id).style;
    let vertical = style.writing_mode.is_vertical();
    let (advance, block, width) = if vertical {
        (y - area.y, area.right() - x, area.height)
    } else {
        (x - area.x, y - area.y, area.width)
    };
    let layout = tree.control_text(
        style,
        text,
        dom.is_html_element(el, "textarea").then_some(width.max(1.)),
    );
    if block >= layout.height() {
        return Some(text.encode_utf16().count() as u32);
    }
    if block < 0. {
        return Some(0);
    }
    let cursor = catpaw_text::parley::Cursor::from_point(&layout, advance, block);
    Some(
        text.get(..cursor.index())
            .unwrap_or(text)
            .encode_utf16()
            .count() as u32,
    )
}

pub fn svg_bounds(page: &PageState, node: NodeId, stroke: bool) -> ObjectId {
    let r = with_layout(page, |tree, _| tree.svg_bounds(node, stroke)).unwrap_or_default();
    rect_object(page, r)
}

/// Return the physical edge of the shaped cluster at a control offset.
pub fn control_caret_rect(page: &PageState, node: NodeId, offset: u32) -> Option<ObjectId> {
    use catpaw_text::parley::{Affinity, Cursor};
    let rect = with_layout(page, |tree, dom| {
        let id = tree.box_of(node)?;
        let area = tree.content_box(id);
        let style = &tree.get(id).style;
        let vertical = style.writing_mode.is_vertical();
        let multiline = dom.is_html_element(node, "textarea");
        let text = page
            .form_state
            .borrow()
            .get(&node)
            .and_then(|s| s.value.clone())
            .unwrap_or_else(|| {
                if multiline {
                    dom.text_content(node)
                } else {
                    dom.attr(node, "value").unwrap_or_default().into()
                }
            });
        let advance = if vertical { area.height } else { area.width };
        let layout = tree.control_text(style, &text, multiline.then_some(advance.max(1.)));
        let mut units = 0;
        let mut byte = 0;
        for ch in text.chars() {
            if units >= offset {
                break;
            }
            units += ch.len_utf16() as u32;
            byte += ch.len_utf8();
        }
        let bounds =
            Cursor::from_byte_index(&layout, byte, Affinity::Downstream).geometry(&layout, 0.);
        let shift = if multiline {
            0.
        } else {
            ((if vertical { area.width } else { area.height }) - layout.height()) * 0.5
        };
        let extent = (bounds.y1 - bounds.y0) as f32;
        let r = if vertical {
            Rect::new(
                area.right() - shift - bounds.y1 as f32,
                area.y + bounds.x0 as f32,
                extent,
                0.,
            )
        } else {
            Rect::new(
                area.x + bounds.x0 as f32,
                area.y + shift + bounds.y0 as f32,
                0.,
                extent,
            )
        };
        Some(to_viewport(
            page,
            tree.visual_rect(id, r),
            in_fixed(tree, node),
        ))
    })?;
    Some(rect_object(page, rect))
}

fn caret_hit(
    page: &PageState,
    styles: &StyleEngine,
    tree: &LayoutTree,
    dom: &Dom,
    point: (f32, f32),
    scroll: (f32, f32),
    roots: &[NodeId],
) -> Option<(NodeId, u32)> {
    let (x, y) = point;
    if x < 0. || y < 0. || x >= tree.viewport().width || y >= tree.viewport().height {
        return None;
    }
    let el = tree
        .hit_test(dom, x + scroll.0, y + scroll.1, scroll)?
        .element;
    let (x, y) = if in_fixed(tree, el) {
        (x, y)
    } else {
        (x + scroll.0, y + scroll.1)
    };
    let before = |n| -> Option<(NodeId, u32)> {
        let parent = dom.parent(n)?;
        Some((parent, dom.children(parent).position(|c| c == n)? as u32))
    };
    let mut root = dom.root_of(el);
    let mut retarget = None;
    while let Some(host) = dom.shadow_host(root) {
        if !roots.contains(&root) {
            retarget = Some(host);
        }
        root = dom.root_of(host);
    }
    if let Some(host) = retarget {
        return before(host);
    }
    if dom.is_html_element(el, "textarea") || dom.is_html_element(el, "input") {
        let value = if std::ptr::eq(dom, &*page.dom.borrow()) {
            page.form_state
                .borrow()
                .get(&el)
                .and_then(|s| s.value.clone())
        } else {
            None
        }
        .unwrap_or_else(|| {
            if dom.is_html_element(el, "textarea") {
                dom.text_content(el)
            } else {
                dom.attr(el, "value").unwrap_or_default().into()
            }
        });
        return Some((el, control_offset(tree, dom, el, &value, x, y)?));
    }
    if let Some(id) = tree.box_of(el)
        && tree.get(id).kind == catpaw_layout::BoxKind::Replaced
        && !dom.local_name(el).is_some_and(|n| &**n == "svg")
    {
        return before(el);
    }
    for ancestor in std::iter::once(el).chain(dom.ancestors(el)) {
        if dom.local_name(ancestor).is_some_and(|n| &**n == "svg")
            && let Some(id) = tree.box_of(ancestor)
        {
            let r = tree.visual_rect(id, tree.content_box(id));
            return catpaw_layout::svg::text_offset(tree, dom, styles, ancestor, r, x, y)
                .or(Some((el, 0)));
        }
    }
    let mut best = None;
    for node in dom.descendants(el) {
        if dom.node(node).as_text().is_none() {
            continue;
        }
        if let Some((offset, dist)) = tree.nearest_text_offset(dom, node, x, y)
            && best.is_none_or(|(_, _, d)| dist < d)
        {
            best = Some((node, offset, dist));
        }
    }
    Some(best.map(|(n, o, _)| (n, o)).unwrap_or((el, 0)))
}

pub fn caret_position(
    page: &PageState,
    document: NodeId,
    x: f32,
    y: f32,
    roots: &[NodeId],
) -> Option<(NodeId, u32)> {
    if document == page.document() {
        return stylesheets::with_engine(page, |engine, dom| {
            update_layout(page, engine, dom);
            let tree = page.layouts.tree.borrow();
            caret_hit(
                page,
                engine,
                tree.as_ref()?,
                dom,
                (x, y),
                window_scroll(page),
                roots,
            )
        });
    }
    with_frame_layout(page, document, |engine, tree, dom, root| {
        let (node, offset) = caret_hit(page, engine, tree, dom, (x, y), (0., 0.), &[])?;
        let idx = dom.descendants(root).position(|n| n == node)?;
        Some((page.dom.borrow().descendants(document).nth(idx)?, offset))
    })?
}

/// `elementFromPoint`: viewport coordinates in, the topmost element out.
pub(crate) fn element_from_point(page: &PageState, x: f32, y: f32) -> Option<NodeId> {
    let viewport = viewport(page);
    if x < 0.0 || y < 0.0 || x >= viewport.width || y >= viewport.height {
        return None;
    }
    let (sx, sy) = window_scroll(page);
    with_layout(page, |tree, dom| {
        if !page.captures.borrow().is_empty() {
            let mut list = tree.hit_stack(dom, x + sx, y + sy, (sx, sy));
            crate::view_transitions::retarget_hits(page, dom, x, y, &mut list);
            return list.into_iter().next();
        }
        tree.hit_test(dom, x + sx, y + sy, (sx, sy))
            .map(|hit| hit.element)
    })
}

/// Public hit testing retargets shadow-internal hits for the requested
/// tree scope. Native input and the caret implementation keep raw targets.
pub fn scope_hits(page: &PageState, scope: NodeId, x: f32, y: f32) -> Vec<NodeId> {
    if !x.is_finite() || !y.is_finite() || x < 0. || y < 0. {
        return Vec::new();
    }
    let hits = |tree: &LayoutTree, dom: &Dom, scroll: (f32, f32), scope: NodeId| {
        let view = tree.viewport();
        if x >= view.width || y >= view.height {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let mut list = Vec::new();
        for mut node in tree.hit_stack(dom, x + scroll.0, y + scroll.1, scroll) {
            loop {
                let root = dom.root_of(node);
                if root == scope || dom.shadow_contains(root, scope) {
                    break;
                }
                let Some(host) = dom.shadow_host(root) else {
                    break;
                };
                node = host;
            }
            if seen.insert(node) {
                list.push(node);
            }
        }
        list
    };
    if scope == page.document() || page.dom.borrow().shadow_host(scope).is_some() {
        return with_layout(page, |tree, dom| {
            let mut list = hits(tree, dom, window_scroll(page), scope);
            if x < tree.viewport().width && y < tree.viewport().height {
                crate::view_transitions::retarget_hits(page, dom, x, y, &mut list);
            }
            list
        });
    }
    with_frame_layout(page, scope, |_, tree, dom, root| {
        let source = page.dom.borrow();
        let mapping = dom
            .descendants(root)
            .zip(source.descendants(scope))
            .collect::<HashMap<_, _>>();
        hits(tree, dom, (0., 0.), root)
            .into_iter()
            .filter_map(|n| mapping.get(&n).copied())
            .collect()
    })
    .unwrap_or_default()
}

/// A PNG of the page as laid out now: the viewport at its scroll position,
/// or the whole document.
pub fn screenshot(page: &PageState, full_page: bool) -> Vec<u8> {
    let mut pixels = render_surface(page, full_page);
    if !full_page {
        crate::view_transitions::composite(page, &mut pixels);
    }
    catpaw_paint::encode_png(pixels)
}

pub(crate) fn render_surface(page: &PageState, full_page: bool) -> catpaw_paint::Pixmap {
    render_tree(
        page,
        full_page,
        false,
        &std::cell::Cell::new(16 * 1024 * 1024),
        None,
    )
}

pub(crate) fn render_part(
    page: &PageState,
    owner: Option<NodeId>,
    named: &std::collections::HashSet<NodeId>,
) -> catpaw_paint::Pixmap {
    render_tree(
        page,
        false,
        true,
        &std::cell::Cell::new(16 * 1024 * 1024),
        Some(catpaw_paint::TransitionLayer { owner, named }),
    )
}

/// Composite a committed child surface without exposing the child DOM
/// to its parent realm. Share the pixel budget across all nested frames.
pub fn embedded_viewport(
    page: &PageState,
    element: NodeId,
    remaining: &std::cell::Cell<u64>,
) -> Option<catpaw_paint::Pixmap> {
    let frame = page.frames.child_of(element)?;
    let child = page.frames.tree().borrow().active_document(frame)?;
    let rect = viewport(&child);
    let scale = child.config.device_pixel_ratio;
    let w = (rect.width as f64 * scale as f64).round() as u64;
    let h = (rect.height as f64 * scale as f64).round() as u64;
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return None;
    }
    remaining.set(remaining.get().checked_sub(w * h)?);
    Some(render_tree(&child, false, true, remaining, None))
}

/// Paint the current viewport after bringing the live layout up to date.
/// The caller supplies its separate capture pipeline when a paint needs
/// additional resources (for example, a URL background).
pub fn capture_viewport(page: &PageState) -> Option<catpaw_paint::Pixmap> {
    let missing = std::cell::Cell::new(false);
    let mut map = render_tree_checked(
        page,
        false,
        false,
        &std::cell::Cell::new(16 * 1024 * 1024),
        None,
        &missing,
    );
    if missing.get() {
        return None;
    }
    crate::view_transitions::composite(page, &mut map);
    Some(map)
}

fn render_tree(
    page: &PageState,
    full_page: bool,
    embedded: bool,
    remaining: &std::cell::Cell<u64>,
    layer: Option<catpaw_paint::TransitionLayer<'_>>,
) -> catpaw_paint::Pixmap {
    render_tree_checked(
        page,
        full_page,
        embedded,
        remaining,
        layer,
        &std::cell::Cell::new(false),
    )
}

fn render_tree_checked(
    page: &PageState,
    full_page: bool,
    embedded: bool,
    remaining: &std::cell::Cell<u64>,
    layer: Option<catpaw_paint::TransitionLayer<'_>>,
    missing: &std::cell::Cell<bool>,
) -> catpaw_paint::Pixmap {
    with_layout(page, |tree, dom| {
        let viewport = viewport(page);
        let (width, height, scroll) = if full_page {
            let (w, h) = document_scroll_size(page, tree, dom);
            // Bounded, as browsers bound their screenshots.
            (
                w.clamp(1.0, 16384.0).ceil() as u32,
                h.clamp(1.0, 16384.0).ceil() as u32,
                (0.0, 0.0),
            )
        } else {
            (
                viewport.width.max(1.0) as u32,
                viewport.height.max(1.0) as u32,
                window_scroll(page),
            )
        };
        let focused = page.document_state.borrow().focused;
        let render = if embedded {
            catpaw_paint::render_embedded
        } else {
            catpaw_paint::render_content
        };
        let options = catpaw_paint::Options {
            width,
            height,
            scroll,
            scale: page.config.device_pixel_ratio as f32,
        };
        let content = catpaw_paint::Content {
            fragment_effect: Some(crate::svg_raster::fragment_effect),
            highlights: &crate::text_highlights(page, tree, dom),
            replaced: &|node| {
                embedded_viewport(page, node, remaining)
                    .or_else(|| page.canvases.pixmap(node))
                    .or_else(|| crate::media_elements::video_frame(page, node).map(|v| v.0))
                    .map(std::sync::Arc::new)
                    .or_else(|| page.canvases.display_image(node, page.clock.peek()))
            },
            vector: &|node| page.canvases.vector_for(node),
            background: &|_| {
                missing.set(true);
                None
            },
            controls: &|node| crate::faces::control_face(page, dom, node),
            focused,
        };
        if let Some(layer) = layer {
            catpaw_paint::transition_layer(tree, dom, &options, &content, layer)
        } else {
            render(tree, dom, &options, &content)
        }
    })
}

/// A `DOMRectList`.
pub struct RectListObject {
    rects: Vec<RectEntry>,
}

#[derive(Clone, Copy)]
enum RectEntry {
    Pending(Rect),
    Live(ObjectId),
}
crate::platform_object!(
    RectListObject,
    DOMRectList,
    pinned = |list| list
        .rects
        .iter()
        .filter_map(|slot| match *slot {
            RectEntry::Pending(_) => None,
            RectEntry::Live(id) => Some(id),
        })
        .collect()
);

pub(crate) fn rect_list(page: &PageState, rects: Vec<Rect>) -> ObjectId {
    page.alloc(RectListObject {
        rects: rects.into_iter().map(RectEntry::Pending).collect(),
    })
}

pub(crate) fn rect_object(page: &PageState, rect: Rect) -> ObjectId {
    page.alloc(element::RectObject {
        iface: InterfaceId::DOMRect,
        x: f64::from(rect.x),
        y: f64::from(rect.y),
        width: f64::from(rect.width),
        height: f64::from(rect.height),
    })
}

impl web::DOMRectListImpl for crate::Web {
    fn length(cx: &mut Cx<'_>, this: ObjectId) -> catpaw_js::Fallible<u32> {
        cx.page
            .with::<RectListObject, _>(this, |l| l.rects.len() as u32)
    }

    fn item(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> catpaw_js::Fallible<Option<ObjectId>> {
        let rect = cx
            .page
            .with::<RectListObject, _>(this, |l| l.rects.get(index as usize).copied())?;
        let Some(entry) = rect else {
            return Ok(None);
        };
        let id = match entry {
            RectEntry::Live(id) => id,
            RectEntry::Pending(bounds) => {
                let id = rect_object(cx.page, bounds);
                cx.pin(id);
                cx.page.with::<RectListObject, _>(this, |list| {
                    list.rects[index as usize] = RectEntry::Live(id)
                })?;
                id
            }
        };
        Ok(Some(id))
    }

    fn indexed_get(
        cx: &mut Cx<'_>,
        this: ObjectId,
        index: u32,
    ) -> catpaw_js::Fallible<Option<ObjectId>> {
        <Self as web::DOMRectListImpl>::item(cx, this, index)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use catpaw_dom::{Attr, LocalName, QualName, ns};
    use url::Url;

    use super::*;
    use crate::page::PageConfig;

    /// A page whose document is `html`, without script.
    pub(crate) fn page_with(html: &str) -> PageState {
        let page = PageState::new(
            Url::parse("https://example.test/dir/page.html").unwrap(),
            PageConfig {
                viewport_width: 800,
                viewport_height: 600,
                ..PageConfig::default()
            },
        );
        let document = page.dom.borrow().document();
        catpaw_dom::parse_document_into(&page.dom, document, html, &Default::default());
        page
    }

    pub(crate) fn find(page: &PageState, id: &str) -> NodeId {
        let dom = page.dom.borrow();
        dom.descendants(dom.document())
            .find(|&n| dom.attr(n, "id") == Some(id))
            .unwrap()
    }

    pub(crate) fn set_attr(page: &PageState, el: NodeId, local: &str, value: &str) {
        page.dom
            .borrow_mut()
            .element_mut(el)
            .unwrap()
            .set_attr(QualName::new(None, ns!(), LocalName::from(local)), value);
    }

    fn height(page: &PageState, id: &str) -> f32 {
        bounding_client_rect(page, find(page, id)).height
    }

    fn builds(page: &PageState) -> u64 {
        page.layouts.builds.get()
    }

    /// The first element of the document with this local name.
    fn first(page: &PageState, local: &str) -> NodeId {
        let dom = page.dom.borrow();
        dom.descendants(dom.document())
            .find(|&n| dom.is_html_element(n, local))
            .unwrap()
    }

    const DOCUMENT: &str = r#"<!doctype html><html><head><title>t</title></head>
        <body style="margin:0"><div id=a style="height:50px"></div>
        <p id=p>text</p><img id=img width=10 height=20><div id=hidden hidden><b id=b>x</b></div>"#;

    #[test]
    fn definite_blocks_defer_text_but_match_full_layout() {
        let mut html = String::from(
            "<!doctype html><style>body{margin:0}section{width:455px}article{height:26px}b{margin:0 8px}</style><section id=s>",
        );
        for i in 0..80 {
            html.push_str(&format!(
                "<article id=r{i}><b>{i}</b><span>data</span></article>"
            ));
        }
        html.push_str("</section><script></script>");
        let page = page_with(&html);
        let last = find(&page, "r79");
        let section = find(&page, "s");
        let r = bounding_client_rect(&page, last);
        assert_eq!(r, Rect::new(0., 79. * 26., 455., 26.));
        assert_eq!(offsets(&page, section).height, 80. * 26.);
        assert_eq!(offsets(&page, last).parent, Some(first(&page, "body")));
        assert_eq!(builds(&page), 0);
        set_attr(&page, find(&page, "r4"), "style", "height:9px");
        let edited = bounding_client_rect(&page, last);
        assert_eq!(edited.y, r.y - 17.);
        assert_eq!(builds(&page), 0);
        let inline = first(&page, "b");
        assert!(bounding_client_rect(&page, inline).width > 0.);
        assert_eq!(builds(&page), 1);
        assert_eq!(edited, bounding_client_rect(&page, last));
        assert_eq!(offsets(&page, section).height, 80. * 26. - 17.);
    }

    #[test]
    fn relative_blocks_retain_offset_parent_and_origin() {
        let page = page_with(
            "<!doctype html><style>body{margin:0}article{position:relative;width:208px}div{height:17px}</style><div></div><article id=a><div></div><div id=b>wrapped</div></article>",
        );
        let b = find(&page, "b");
        let parent = find(&page, "a");
        assert_eq!(offsets(&page, b).parent, Some(parent));
        assert_eq!(offsets(&page, b).top, 17.);
        assert_eq!(used_size(&page, b), Some((208., 17.)));
        assert_eq!(client_box(&page, parent), Rect::new(0., 0., 208., 34.));
        assert_eq!(
            bounding_client_rect(&page, b),
            Rect::new(0., 34., 208., 17.)
        );
        assert_eq!(builds(&page), 0);
        set_attr(&page, parent, "style", "top:5px");
        assert_eq!(bounding_client_rect(&page, b).y, 39.);
        assert_eq!(builds(&page), 1);
        assert_eq!(offsets(&page, b).top, 17.);
    }

    #[test]
    fn ambiguous_blocks_require_full_layout() {
        let items = "<div><em>x</em></div>".repeat(50);
        for css in [
            "div{height:auto}",
            "body{display:flex}",
            "em{float:right}",
            "div{margin-bottom:4px}",
            "div{transform:translateY(4px)}",
            "div{min-height:80px}",
            "div::after{content:'more'}",
            "div{contain:size}",
            "div{border:1px solid}",
        ] {
            let page = page_with(&format!(
                "<!doctype html><style>body{{margin:0}}div{{height:20px}}{css}</style><section id=p>{items}</section>"
            ));
            let _ = height(&page, "p");
            assert_eq!(builds(&page), 1, "{css}");
        }
    }

    #[test]
    fn writes_nothing_shown_depends_on_keep_the_layout() {
        let page = page_with(DOCUMENT);
        assert_eq!(height(&page, "a"), 50.0);
        assert_eq!(builds(&page), 1);
        let restyles = stylesheets::restyle_counts(&page);

        // Bookkeeping does not even move the version.
        let version = page.dom.borrow().version();
        let a = find(&page, "a");
        page.dom.borrow_mut().set_script_already_started(a, true);
        page.dom
            .borrow_mut()
            .set_custom_element_state(a, catpaw_dom::CustomElementState::Failed);
        assert_eq!(page.dom.borrow().version(), version);
        assert_eq!(height(&page, "a"), 50.0);

        // An attribute no selector reads, the same value again, the title,
        // a script in the head, what is inside `display: none`: the tree
        // stays.
        set_attr(&page, a, "data-x", "1");
        set_attr(&page, a, "style", "height:50px");
        let title = first(&page, "title");
        {
            let mut dom = page.dom.borrow_mut();
            let text = dom.first_child(title).unwrap();
            dom.node_mut(text).kind = NodeKind::Text("another title".into());
            let head = dom.parent(title).unwrap();
            let script = dom.create_html_element("script", vec![Attr::html("src", "x.js")]);
            dom.append_child(head, script);
        }
        set_attr(&page, find(&page, "b"), "class", "y");
        assert_eq!(height(&page, "a"), 50.0);
        assert_eq!(builds(&page), 1, "nothing shown changed");
        assert_eq!(
            stylesheets::restyle_counts(&page).0,
            restyles.0,
            "no restyle from scratch"
        );
    }

    #[test]
    fn writes_that_show_differently_rebuild_the_layout() {
        let page = page_with(DOCUMENT);
        assert_eq!(height(&page, "a"), 50.0);
        assert_eq!(builds(&page), 1);
        let restyles = stylesheets::restyle_counts(&page).0;

        // A style attribute.
        set_attr(&page, find(&page, "a"), "style", "height:70px");
        assert_eq!(height(&page, "a"), 70.0);
        assert_eq!(builds(&page), 2);

        // The attributes a replaced element is sized by.
        set_attr(&page, find(&page, "img"), "height", "30");
        assert_eq!(height(&page, "img"), 30.0);
        assert_eq!(builds(&page), 3);

        // Text that is shown.
        let line = height(&page, "p");
        let p = find(&page, "p");
        {
            let mut dom = page.dom.borrow_mut();
            let text = dom.first_child(p).unwrap();
            dom.node_mut(text).kind = NodeKind::Text("text ".repeat(400));
        }
        assert!(height(&page, "p") > line);
        assert_eq!(builds(&page), 4);

        // Something shown again.
        let hidden = find(&page, "hidden");
        page.dom
            .borrow_mut()
            .element_mut(hidden)
            .unwrap()
            .remove_attr("hidden");
        assert!(height(&page, "b") > 0.0);
        assert_eq!(builds(&page), 5);

        // A new element.
        let body = first(&page, "body");
        {
            let mut dom = page.dom.borrow_mut();
            let div = dom.create_html_element(
                "div",
                vec![Attr::html("id", "new"), Attr::html("style", "height:5px")],
            );
            dom.append_child(body, div);
        }
        assert_eq!(height(&page, "new"), 5.0);
        assert_eq!(builds(&page), 6);
        assert_eq!(
            stylesheets::restyle_counts(&page).0,
            restyles,
            "every restyle was incremental"
        );
    }
}
