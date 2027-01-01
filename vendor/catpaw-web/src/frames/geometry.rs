//! CSSOM View queries on documents exposed through a same-origin frame.
use super::{DocumentMirror, NodeId, PageState};
use crate::layout;
use catpaw_dom::Dom;

fn with_source<T>(
    page: &PageState,
    doc: NodeId,
    f: impl FnOnce(&PageState, &DocumentMirror) -> Option<T>,
) -> Option<T> {
    let frames = &page.frames;
    let element = frames.document_owner(doc)?;
    let id = frames.child_of(element)?;
    let tree = frames.tree();
    let tree = tree.try_borrow().ok()?;
    if !tree.may_read(page, id) {
        return None;
    }
    let peer = tree.active_document(id)?;
    drop(tree);
    if !frames.viewing_source(element, &peer.dom) {
        return None;
    }
    let mirrors = frames.mirrors.try_borrow().ok()?;
    let mirror = mirrors.get(&doc)?;
    if peer.dom.try_borrow().ok()?.version() != mirror.version {
        return None;
    }
    f(&peer, mirror)
}

/// Offsets are relative to an offset parent in the element's own viewport.
/// Never consult an embedding page's box tree for a live child document.
pub fn offsets(page: &PageState, node: NodeId) -> [i32; 4] {
    let measured = |page: &PageState, node| {
        let rect = layout::offsets(page, node);
        [rect.left, rect.top, rect.width, rect.height].map(|v| v.round() as i32)
    };
    if !page.frames.mirrors.borrow().is_empty() {
        let doc = page.dom.borrow().owner_document(node);
        if let Some(result) = with_source(page, doc, |peer, mirror| {
            let source = mirror
                .nodes
                .iter()
                .find_map(|(&src, &view)| (view == node).then_some(src))?;
            Some(measured(peer, source))
        }) {
            return result;
        }
    }
    measured(page, node)
}

/// Map hits back by node identity, including areas with no principal box.
pub fn document_hits(page: &PageState, doc: NodeId, x: f32, y: f32) -> Vec<NodeId> {
    let hit = |page: &PageState, doc| {
        let mut hits = layout::scope_hits(page, doc, x, y);
        // Layout may have emitted the area of a later map matched by
        // name. HTML hash-name parsing considers IDs in the same order.
        let dom = page.dom.borrow();
        let prior = hits
            .first()
            .is_some_and(|&n| dom.is_html_element(n, "area"));
        if let Some(&image) = hits.get(usize::from(prior)) {
            if let Some(map) = image_map(&dom, image) {
                if prior {
                    if dom.ancestors(hits[0]).any(|n| n == map) {
                        return hits;
                    }
                    hits.remove(0);
                }
                drop(dom);
                let rect = layout::bounding_client_rect(page, image);
                let dom = page.dom.borrow();
                if let Some(area) = dom.descendants(map).find(|&node| {
                    dom.is_html_element(node, "area")
                        && contains(&dom, node, x - rect.x, y - rect.y)
                }) {
                    hits.insert(0, area);
                }
            }
        }
        hits
    };
    with_source(page, doc, |peer, mirror| {
        Some(
            hit(peer, peer.document())
                .into_iter()
                .filter_map(|n| mirror.nodes.get(&n).copied())
                .collect(),
        )
    })
    .unwrap_or_else(|| hit(page, doc))
}

fn image_map(dom: &Dom, image: NodeId) -> Option<NodeId> {
    if !dom.is_html_element(image, "img") {
        return None;
    }
    // Hash-name references use the literal suffix after the first '#'.
    // Do not URL-decode the fragment or trim the map's name.
    let (_, name) = dom.attr(image, "usemap")?.split_once('#')?;
    if name.is_empty() {
        return None;
    }
    dom.descendants(dom.root_of(image)).find(|&node| {
        dom.is_html_element(node, "map")
            && (dom.attr(node, "name") == Some(name) || dom.attr(node, "id") == Some(name))
    })
}

fn contains(dom: &Dom, area: NodeId, x: f32, y: f32) -> bool {
    let shape = dom.attr(area, "shape").unwrap_or("").to_ascii_lowercase();
    if shape == "default" {
        return true;
    }
    let Some(coords) = dom.attr(area, "coords") else {
        return false;
    };
    let values: Vec<f32> = coords
        .split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .filter(|v: &f32| v.is_finite())
        .collect();
    match (shape.as_str(), values.as_slice()) {
        ("circle" | "circ", [cx, cy, r, ..]) => *r > 0. && (x - cx).hypot(y - cy) <= *r,
        ("poly" | "polygon", _) if values.len() >= 6 => {
            let points = values.chunks_exact(2);
            let mut previous = points.clone().next_back().unwrap();
            let mut inside = false;
            for point in points {
                let (x0, y0, x1, y1) = (previous[0], previous[1], point[0], point[1]);
                let cross = (x - x0) * (y1 - y0) - (y - y0) * (x1 - x0);
                if cross == 0.
                    && (x0.min(x1)..=x0.max(x1)).contains(&x)
                    && (y0.min(y1)..=y0.max(y1)).contains(&y)
                {
                    return true;
                }
                if (y0 > y) != (y1 > y) && (cross < 0.) == (y1 > y0) {
                    inside = !inside;
                }
                previous = point;
            }
            inside
        }
        ("circle" | "circ" | "poly" | "polygon", _) => false,
        (_, [x0, y0, x1, y1, ..]) => {
            (x0.min(*x1)..=x0.max(*x1)).contains(&x) && (y0.min(*y1)..=y0.max(*y1)).contains(&y)
        }
        _ => false,
    }
}
