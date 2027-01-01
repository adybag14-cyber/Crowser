//! Paint holding for same-document view transitions. Old pixels stay
//! visible through the update callback and fade into a live new view.

use crate::{PageState, layout, stylesheets};
use catpaw_dom::NodeId;
use catpaw_layout::Rect;
use catpaw_paint::Pixmap;
use catpaw_style::ComputedStyle;
use std::collections::HashMap;
use stylesheets::view_styles::{Kind, Rules, Target};
#[path = "transition_layers.rs"]
mod layers;
use layers::Scene;

pub(crate) struct Capture {
    old: Pixmap,
    bounds: Rect,
    started: Option<f64>,
    duration: f64,
    document: bool,
    scene: Option<Scene>,
    participants: HashMap<String, Participant>,
}

// Keep one record per generated group. Retain the old cascade if the
// update removes a participant, but resolve the new style on demand.
#[derive(Default)]
struct Participant {
    old: Option<ComputedStyle>,
    new: Option<NodeId>,
}

/// Only the old viewport can cross a navigation. Never transfer DOM
/// handles or a JS value from the discarded document into its successor.
pub struct NavigationSnapshot {
    origin: url::Origin,
    previous: String,
    mode: &'static str,
    old: Option<(Pixmap, Option<Scene>)>,
}

fn opt_in(page: &PageState) -> Option<Vec<String>> {
    if page.config.sandbox_origin || page.config.sandbox_scripts || page.frames.hidden() {
        return None;
    }
    // Avoid constructing a style engine for a page with no author sheets.
    if page.styles.adopted.borrow().is_empty() {
        let d = page.dom.borrow();
        if !d
            .descendants(d.document())
            .any(|n| d.is_html_element(n, "style") || d.is_html_element(n, "link"))
        {
            return None;
        }
    }
    stylesheets::with_styles(page, |engine, _| engine.navigation_transition_types())
}

fn navigation_event(
    cx: &mut crate::page::Cx<'_>,
    outgoing: bool,
    types: Option<Vec<String>>,
    target: Option<&url::Url>,
    mode: &str,
) -> bool {
    use crate::events;
    use catpaw_js::{EventTargetRef, Value};
    let name = if outgoing { "pageswap" } else { "pagereveal" };
    if types.is_none() && !events::has_listeners(cx.page, EventTargetRef::Window, name) {
        let d = cx.dom();
        let attr = if outgoing {
            "onpageswap"
        } else {
            "onpagereveal"
        };
        if !d
            .child_elements(d.document())
            .flat_map(|html| d.child_elements(html))
            .any(|n| {
                (d.is_html_element(n, "body") || d.is_html_element(n, "frameset"))
                    && d.attr(n, attr).is_some()
            })
        {
            return false;
        }
    }
    let args = [
        Value::String(name.into()),
        types.map_or(Value::Null, |v| {
            Value::Array(v.into_iter().map(Value::String).collect())
        }),
        target.map_or(Value::Null, |url| Value::String(url.to_string())),
        Value::String(mode.into()),
    ];
    let Ok(Value::Object(id)) = cx.script.navigation_lifecycle("navigationEvent", &args) else {
        return false;
    };
    cx.pin(id);
    let _ = cx
        .page
        .with::<events::Event, _>(id, |event| event.trusted = true);
    events::dispatch(cx, EventTargetRef::Window, id);
    let transition = cx.script.navigation_lifecycle(
        "completeNavigation",
        &[Value::Object(id), Value::Bool(outgoing)],
    );
    cx.unpin(id);
    matches!(transition, Ok(Value::Bool(true)))
}

/// Called after beforeunload, before pagehide. The handler can still
/// change what will be captured or call skipTransition.
pub fn swap(
    cx: &mut crate::page::Cx<'_>,
    target: &url::Url,
    mode: &'static str,
    eligible: bool,
) -> Option<NavigationSnapshot> {
    let current = cx.page.url.borrow().clone();
    let origin = current.origin();
    let same = eligible
        && origin.is_tuple()
        && origin == target.origin()
        && !cx.page.config.sandbox_origin
        && matches!(current.scheme(), "http" | "https")
        && matches!(target.scheme(), "http" | "https");
    let types = if same && mode != "reload" {
        opt_in(cx.page)
    } else {
        None
    };
    let animate = navigation_event(cx, true, types, same.then_some(target), mode);
    if !same {
        return None;
    }
    let old = if animate {
        let view = layout::viewport(cx.page);
        let scale = cx.page.config.device_pixel_ratio as f32;
        let size = view.width * view.height * scale * scale;
        let used: usize = cx
            .page
            .captures
            .borrow()
            .values()
            .map(|c| c.old.data().len() + c.scene.as_ref().map_or(0, Scene::bytes))
            .sum();
        let budget = (64usize * 1024 * 1024).saturating_sub(used);
        (size > 0. && size * 4. <= budget as f32).then(|| {
            let old = layout::render_surface(cx.page, false);
            let root = {
                let d = cx.dom();
                d.child_elements(d.document()).next()
            };
            let cost = old.data().len();
            let scene = root.and_then(|root| {
                Scene::snapshot(cx.page, root, budget.saturating_sub(cost), cost, true)
            });
            (old, scene)
        })
    } else {
        None
    };
    Some(NavigationSnapshot {
        origin,
        previous: current.to_string(),
        mode,
        old,
    })
}

pub fn accept_navigation(page: &PageState, swap: Option<NavigationSnapshot>) {
    if let Some(snapshot) = swap
        && !page.config.sandbox_origin
        && !page.config.sandbox_scripts
        && snapshot.origin == page.url.borrow().origin()
    {
        page.navigation_source
            .replace(Some((snapshot.previous.clone(), snapshot.mode)));
        page.incoming_view.replace(Some(snapshot));
    }
}

pub(crate) fn reveal(cx: &mut crate::page::Cx<'_>) {
    if cx.page.revealed.replace(true) {
        return;
    }
    let page = cx.page;
    let old = page.incoming_view.take().and_then(|s| s.old);
    let root = {
        let d = page.dom.borrow();
        d.child_elements(d.document()).next()
    };
    let mut animate = None;
    if let (Some((old, scene)), Some(root)) = (old, root)
        && let Some(types) = opt_in(page)
    {
        let view = layout::viewport(page);
        let scale = page.config.device_pixel_ratio as f32;
        if (view.width * scale).round() as u32 == old.width()
            && (view.height * scale).round() as u32 == old.height()
            && !page.captures.borrow().contains_key(&root)
        {
            let bounds = Rect::new(0., 0., view.width, view.height);
            page.captures.borrow_mut().insert(
                root,
                Capture {
                    old,
                    bounds,
                    started: None,
                    duration: 0.,
                    document: true,
                    scene,
                    participants: HashMap::new(),
                },
            );
            animate = Some(types);
        }
    }
    let installed = animate.is_some();
    if !navigation_event(cx, false, animate, None, "")
        && installed
        && let Some(root) = root
    {
        clear(page, root);
    }
}

// CSS View Transitions 2, update pseudo-element styles. Index only
// participants addressable by name, within the captured subtree.
fn collect_participants(
    page: &PageState,
    root: NodeId,
    participants: &mut HashMap<String, Participant>,
    record: impl Fn(&mut Participant, NodeId, ComputedStyle),
) {
    stylesheets::with_engine(page, |engine, dom| {
        for node in std::iter::once(root).chain(dom.descendants(root)) {
            let Some(style) = engine.computed_style(dom, node, None) else {
                continue;
            };
            let name = style.get("view-transition-name");
            if matches!(name.as_str(), "" | "none" | "match-element")
                || matches!(style.get("display").as_str(), "none" | "contents")
            {
                continue;
            }
            if let Ok(ident) = cssparser::Parser::new(&name).expect_ident_cloned() {
                record(
                    participants.entry(ident.to_string()).or_default(),
                    node,
                    style,
                );
            }
        }
    })
}

pub(crate) fn computed(page: &PageState, root: NodeId, target: &Target, property: &str) -> String {
    let mut target = target.clone();
    let mut source = None;
    let mut current = None;
    let bounds = page.captures.borrow().get(&root).and_then(|c| {
        if target.kind == Kind::Root {
            return Some(c.bounds);
        }
        if c.started.is_some()
            && let Some(group) = c.participants.get(&target.name)
        {
            current = group.new;
            target.only = match target.kind {
                Kind::Old => current.is_none(),
                Kind::New => group.old.is_none(),
                Kind::Group => c.participants.len() == 1,
                Kind::Pair => true,
                Kind::Root | Kind::Children => false,
            };
            source = group.old.clone();
        }
        c.scene.as_ref()?.bounds(&target.name)
    });
    if let Some(node) = current {
        source =
            stylesheets::with_engine(page, |engine, dom| engine.computed_style(dom, node, None));
    }
    if let Some(style) = source {
        target.set_group_style(&style);
    }
    target.rect = bounds;
    if let Some(r) = bounds {
        if matches!(property, "width" | "inline-size") {
            return format!("{}px", r.width);
        }
        if matches!(property, "height" | "block-size") {
            return format!("{}px", r.height);
        }
    }
    Rules::new(page)
        .resolved(page, root, &target)
        .map(|s| s.get(property))
        .unwrap_or_default()
}

fn is_root(page: &PageState, root: NodeId) -> bool {
    let dom = page.dom.borrow();
    dom.child_elements(dom.document()).next() == Some(root)
}

pub fn valid_scope(page: &PageState, root: NodeId) -> bool {
    if !page.dom.borrow().is_connected(root) {
        return false;
    }
    let display = stylesheets::computed_value(page, root, None, "display");
    !matches!(display.as_str(), "" | "none" | "contents" | "inline")
}

pub fn capture(page: &PageState, root: NodeId) -> bool {
    let document = is_root(page, root);
    let viewport = layout::viewport(page);
    let bounds = if document {
        Rect::new(0., 0., viewport.width, viewport.height)
    } else {
        layout::bounding_client_rect(page, root)
    };
    // Bound these additional surfaces independently of normal page rendering.
    let scale = page.config.device_pixel_ratio as f32;
    let cost = viewport.width * viewport.height * scale * scale * 4.;
    let used: usize = page
        .captures
        .borrow()
        .values()
        .map(|v| v.old.data().len() + v.scene.as_ref().map_or(0, Scene::bytes))
        .sum();
    if !cost.is_finite() || cost + used as f32 > 64. * 1024. * 1024. {
        return false;
    }
    let old = layout::render_surface(page, false);
    let scene = if document {
        Scene::capture(
            page,
            root,
            (64usize * 1024 * 1024).saturating_sub(used + old.data().len()),
            old.data().len(),
        )
    } else {
        None
    };
    let mut participants = HashMap::new();
    collect_participants(page, root, &mut participants, |p, _, style| {
        p.old = Some(style)
    });
    page.captures.borrow_mut().insert(
        root,
        Capture {
            old,
            bounds,
            started: None,
            duration: 0.,
            document,
            scene,
            participants,
        },
    );
    true
}

pub fn play(page: &PageState, root: NodeId, default_duration: f64) -> f64 {
    let Some(mut capture) = page.captures.borrow_mut().remove(&root) else {
        return 0.;
    };
    let duration = capture
        .scene
        .as_mut()
        .and_then(|scene| scene.play(page, root))
        .unwrap_or(default_duration);
    collect_participants(page, root, &mut capture.participants, |p, node, _| {
        p.new = Some(node)
    });
    capture.started = Some(page.clock.peek());
    capture.duration = duration;
    if !capture.document {
        capture.bounds = capture
            .bounds
            .union(&layout::bounding_client_rect(page, root));
    }
    page.captures.borrow_mut().insert(root, capture);
    crate::event_loop::request_frame(page);
    duration
}

/// Changes in an ancestor's active transition state can invalidate
/// selectors anywhere inside its subtree.
pub fn set_types(page: &PageState, root: NodeId, types: Option<Vec<String>>) {
    if page.dom.borrow().transition_types(root) == types.as_deref() {
        return;
    }
    page.dom.borrow_mut().set_transition_types(root, types);
    stylesheets::with_engine(page, |engine, _| engine.invalidate());
}

pub fn obscured(page: &PageState, root: NodeId) -> bool {
    page.captures
        .borrow()
        .get(&root)
        .and_then(|c| c.scene.as_ref())
        .is_some_and(|s| s.active() && s.obscured(page))
}

pub(crate) fn retarget_hits(
    page: &PageState,
    dom: &catpaw_dom::Dom,
    x: f32,
    y: f32,
    hits: &mut Vec<NodeId>,
) {
    for (&root, capture) in page.captures.borrow().iter() {
        if let (Some(start), Some(scene)) = (capture.started, capture.scene.as_ref()) {
            scene.retarget_hits(dom, root, page.clock.peek() - start, x, y, hits);
        }
    }
}

pub fn clear(page: &PageState, root: NodeId) {
    set_types(page, root, None);
    if page.captures.borrow_mut().remove(&root).is_some() {
        crate::event_loop::request_frame(page);
    }
}

pub(crate) fn holding(page: &PageState) -> bool {
    page.captures
        .borrow()
        .values()
        .any(|c| c.document && c.started.is_none())
}

/// Blend the captured old paint with the current viewport in premultiplied RGBA.
pub fn composite(page: &PageState, surface: &mut Pixmap) {
    let scale = page.config.device_pixel_ratio as f32;
    let (w, h) = (surface.width(), surface.height());
    let captures = page.captures.borrow();
    for capture in captures.values() {
        if (capture.old.width(), capture.old.height()) != (w, h) {
            continue;
        }
        if let (Some(started), Some(scene)) = (capture.started, capture.scene.as_ref())
            && scene.composite(page, page.clock.peek() - started, surface)
        {
            continue;
        }
        let fraction = match capture.started {
            None => 0.,
            Some(_) if capture.duration <= 0. => 1.,
            Some(t) => ((page.clock.peek() - t) / capture.duration).clamp(0., 1.),
        };
        if fraction >= 1. {
            continue;
        }
        let new = (fraction * 256.).round() as u32;
        let old = 256 - new;
        let area = capture.bounds;
        let x0 = ((area.x * scale).floor() as u32).min(w);
        let x1 = ((area.right() * scale).ceil() as u32).min(w);
        let y0 = ((area.y * scale).floor() as u32).min(h);
        let y1 = (((area.y + area.height) * scale).ceil() as u32).min(h);
        if x0 >= x1 {
            continue;
        }
        for y in y0..y1 {
            let row = 4 * (y * w + x0) as usize..4 * (y * w + x1) as usize;
            for (out, &before) in surface.data_mut()[row.clone()]
                .iter_mut()
                .zip(&capture.old.data()[row])
            {
                *out = ((u32::from(*out) * new + u32::from(before) * old + 128) / 256) as u8;
            }
        }
    }
}
