//! Paint holding for same-document view transitions. Old pixels stay
//! visible through the update callback and fade into a live new view.

use crate::{PageState, layout, stylesheets};
use catpaw_dom::NodeId;
use catpaw_layout::Rect;
use catpaw_paint::Pixmap;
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
}

pub(crate) fn computed(page: &PageState, root: NodeId, target: &Target, property: &str) -> String {
    let bounds = page.captures.borrow().get(&root).and_then(|c| {
        if target.kind == Kind::Root {
            Some(c.bounds)
        } else {
            c.scene.as_ref()?.bounds(&target.name)
        }
    });
    if let Some(r) = bounds {
        if matches!(property, "width" | "inline-size") {
            return format!("{}px", r.width);
        }
        if matches!(property, "height" | "block-size") {
            return format!("{}px", r.height);
        }
    }
    Rules::new(page)
        .resolved(page, root, target)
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
    page.captures.borrow_mut().insert(
        root,
        Capture {
            old,
            bounds,
            started: None,
            duration: 0.,
            document,
            scene,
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
