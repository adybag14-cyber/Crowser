//! Paint holding for same-document view transitions. Old pixels stay
//! visible through the update callback and fade into a live new view.

use crate::{PageState, layout, stylesheets};
use catpaw_dom::NodeId;
use catpaw_layout::Rect;
use catpaw_paint::Pixmap;

pub(crate) struct Capture {
    old: Pixmap,
    bounds: Rect,
    started: Option<f64>,
    duration: f64,
    document: bool,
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
        .map(|v| v.old.data().len())
        .sum();
    if !cost.is_finite() || cost + used as f32 > 64. * 1024. * 1024. {
        return false;
    }
    let old = layout::render_surface(page, false);
    page.captures.borrow_mut().insert(
        root,
        Capture {
            old,
            bounds,
            started: None,
            duration: 0.,
            document,
        },
    );
    true
}

pub fn play(page: &PageState, root: NodeId, duration: f64) {
    if let Some(capture) = page.captures.borrow_mut().get_mut(&root) {
        capture.started = Some(page.clock.peek());
        capture.duration = duration;
        if !capture.document {
            capture.bounds = capture
                .bounds
                .union(&layout::bounding_client_rect(page, root));
        }
    }
    crate::event_loop::request_frame(page);
}

pub fn clear(page: &PageState, root: NodeId) {
    page.dom.borrow_mut().set_transition_types(root, None);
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
