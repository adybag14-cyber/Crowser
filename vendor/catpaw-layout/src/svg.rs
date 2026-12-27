//! Resolve CSS transforms on inline SVG before rasterization. A standalone
//! SVG renderer cannot see stylesheets outside the SVG subtree. Resolve both
//! percentage translations and origins in the element's own reference box.
use super::{LayoutTree, Rect, query};
use catpaw_dom::{Dom, ElementData, NodeId, ns};
use catpaw_style::StyleEngine;
use kurbo::{BezPath, Shape};
use std::fmt::Write;
use style::values::computed::{Length, SVGPaintKind, SVGWidth, Size, TransformBox};
use svgtypes::{LengthUnit, ViewBox};

fn length(v: &str, base: f32, em: f32) -> Option<f32> {
    let n = v.trim().parse::<svgtypes::Length>().ok()?;
    let scale = match n.unit {
        LengthUnit::Percent => base / 100.,
        LengthUnit::None | LengthUnit::Px => 1.,
        LengthUnit::Em => em,
        LengthUnit::Ex => em * 0.5,
        LengthUnit::Cm => 96. / 2.54,
        LengthUnit::In => 96.,
        LengthUnit::Mm => 96. / 25.4,
        LengthUnit::Pt => 96. / 72.,
        LengthUnit::Pc => 16.,
    };
    let result = n.number as f32 * scale;
    result.is_finite().then_some(result)
}

fn geometry(element: &ElementData, view: Rect, em: f32) -> Option<Rect> {
    let attr = |name: &str, base| {
        element
            .attr(name)
            .and_then(|s| length(s, base, em))
            .unwrap_or(0.)
    };
    let x = |name| attr(name, view.width);
    let y = |name| attr(name, view.height);
    Some(match &*element.name.local {
        "rect" | "image" | "foreignObject" | "use" | "svg" => {
            Rect::new(x("x"), y("y"), x("width"), y("height"))
        }
        "circle" | "ellipse" => {
            let (rx, ry) = if &*element.name.local == "circle" {
                let r = attr(
                    "r",
                    view.width.hypot(view.height) * std::f32::consts::FRAC_1_SQRT_2,
                );
                (r, r)
            } else {
                (x("rx"), y("ry"))
            };
            Rect::new(x("cx") - rx, y("cy") - ry, 2. * rx, 2. * ry)
        }
        "line" => {
            let (x1, y1, x2, y2) = (x("x1"), y("y1"), x("x2"), y("y2"));
            Rect::new(x1.min(x2), y1.min(y2), (x1 - x2).abs(), (y1 - y2).abs())
        }
        "polygon" | "polyline" => svgtypes::PointsParser::from(element.attr("points")?)
            .map(|(x, y)| Rect::new(x as f32, y as f32, 0., 0.))
            .reduce(|a, b| a.union(&b))?,
        "path" => {
            let p = BezPath::from_svg(element.attr("d")?).ok()?;
            let r = p.bounding_box();
            Rect::new(
                r.x0 as f32,
                r.y0 as f32,
                r.width() as f32,
                r.height() as f32,
            )
        }
        _ => return None,
    })
}

fn viewport(e: &ElementData, fallback: Rect) -> Rect {
    let Some(v) = e
        .attr("viewBox")
        .or_else(|| e.attr("viewbox"))
        .and_then(|v| v.parse::<ViewBox>().ok())
    else {
        return fallback;
    };
    Rect::new(v.x as f32, v.y as f32, v.w as f32, v.h as f32)
}

fn stroke_width(style: &style::properties::ComputedValues, view: Rect) -> f32 {
    let diag = view.width.hypot(view.height) * std::f32::consts::FRAC_1_SQRT_2;
    let stroke_width = match style.clone_stroke_width() {
        SVGWidth::LengthPercentage(v) => v.0.resolve(Length::new(diag)).px(),
        _ => 1.,
    };
    stroke_width
}

fn local_transform(
    dom: &Dom,
    id: NodeId,
    view: Rect,
    style: &style::properties::ComputedValues,
) -> Option<Matrix> {
    if !query::transformed(style) {
        return Some(Matrix::identity());
    }
    let element = dom.element(id)?;
    let stroke = style.clone_stroke();
    let stroke_width = stroke_width(style, view);
    let em = style.clone_font_size().used_size().px();
    let reference = match style.clone_transform_box() {
        TransformBox::ViewBox => view,
        kind => {
            let mut rect = geometry(element, view, em).or_else(|| {
                dom.children(id)
                    .filter_map(|child| geometry(dom.element(child)?, view, em))
                    .reduce(|a, b| a.union(&b))
            })?;
            if matches!(
                &*element.name.local,
                "rect" | "image" | "foreignObject" | "svg"
            ) {
                if let Size::LengthPercentage(w) = style.clone_width() {
                    rect.width = w.0.resolve(Length::new(view.width)).px()
                }
                if let Size::LengthPercentage(h) = style.clone_height() {
                    rect.height = h.0.resolve(Length::new(view.height)).px()
                }
            }
            if matches!(kind, TransformBox::StrokeBox | TransformBox::BorderBox)
                && !matches!(stroke.kind, SVGPaintKind::None)
            {
                let half = stroke_width * 0.5;
                rect = Rect::new(
                    rect.x - half,
                    rect.y - half,
                    rect.width + 2. * half,
                    rect.height + 2. * half,
                );
            }
            rect
        }
    };
    let m = LayoutTree::transform_about(style, reference, |_| None)?;
    Some(Matrix::new(m.m11, m.m12, m.m21, m.m22, m.m41, m.m42))
}

/// Paint the SVG root as replaced content. The CSS box already owns its
/// transform. Descendant presentation attributes participate in the cascade.
pub fn image(dom: &Dom, styles: &StyleEngine, root: NodeId, width: f32, height: f32) -> String {
    let view = dom.element(root).map_or(Rect::default(), |e| {
        viewport(e, Rect::new(0., 0., width, height))
    });
    let resolve = |id| -> Option<String> {
        let element = dom.element(id)?;
        if element.name.ns != ns!(svg) {
            return None;
        }
        let style = styles.primary_style(id)?;
        let mut css = String::new();
        let stroke_width = stroke_width(&style, view);
        let stroke = style.clone_stroke();
        if matches!(
            &*element.name.local,
            "rect"
                | "path"
                | "line"
                | "ellipse"
                | "circle"
                | "polygon"
                | "polyline"
                | "text"
                | "tspan"
                | "use"
        ) {
            for (key, kind) in [("fill", &style.clone_fill().kind), ("stroke", &stroke.kind)] {
                match kind {
                    SVGPaintKind::Color(v) => {
                        let srgb = v
                            .resolve_to_absolute(&style.clone_color())
                            .to_color_space(style::color::ColorSpace::Srgb);
                        let c = srgb.raw_components();
                        if key == "fill"
                            && c[0] == 0.
                            && c[1] == 0.
                            && c[2] == 0.
                            && c[3] == 1.
                            && element.attr("fill").is_none()
                        {
                            continue;
                        }
                        let byte = |f: f32| (f.clamp(0., 1.) * 255.).round() as u8;
                        let _ = write!(
                            css,
                            "{key}:rgba({},{},{},{});",
                            byte(c[0]),
                            byte(c[1]),
                            byte(c[2]),
                            c[3]
                        );
                    }
                    SVGPaintKind::None if key == "fill" || element.attr("stroke").is_some() => {
                        let _ = write!(css, "{key}:none;");
                    }
                    _ => {}
                }
            }
            if !matches!(stroke.kind, SVGPaintKind::None)
                && (stroke_width != 1. || element.attr("stroke-width").is_none())
            {
                let _ = write!(css, "stroke-width:{stroke_width};");
            }
        }
        if !query::transformed(&style) && element.attr("transform").is_none() {
            return (!css.is_empty()).then_some(css);
        }
        if id == root {
            return Some("transform:matrix(1,0,0,1,0,0);transform-origin:0 0".into());
        }
        let m = local_transform(dom, id, view, &style)?;
        let mut v = [m.m11, m.m12, m.m21, m.m22, m.m31, m.m32];
        if !v.iter().all(|x| x.is_finite()) {
            return None;
        }
        // Normalize round-off on quarter turns to avoid fuzzy raster edges.
        for x in &mut v {
            if (*x - x.round()).abs() < 0.00001 {
                *x = x.round()
            }
        }
        let [a, b, c, d, e, f] = v;
        let _ = write!(
            css,
            "transform:matrix({a},{b},{c},{d},{e},{f});transform-origin:0 0"
        );
        Some(css)
    };
    catpaw_dom::serialize::svg_image_with_style(dom, root, width, height, &resolve)
}

type Matrix = euclid::default::Transform2D<f32>;

/// An SVG graphics element has a local user-space box for getBBox and
/// a map to the outermost inline viewport. Keep its local shape for hits.
pub(crate) struct Graphic {
    owner: super::BoxId,
    bounds: Rect,
    transform: Matrix,
    viewport: Rect,
    stroke: f32,
    fill: bool,
    pointer: bool,
    group: bool,
    text: Vec<TextCluster>,
}

struct TextCluster {
    span: std::ops::Range<usize>,
    rect: Rect,
    rtl: bool,
}

fn map_rect(m: Matrix, r: Rect) -> Rect {
    let mut bounds = None::<Rect>;
    for (x, y) in [
        (r.x, r.y),
        (r.right(), r.y),
        (r.right(), r.bottom()),
        (r.x, r.bottom()),
    ] {
        let p = m.transform_point(euclid::point2(x, y));
        let q = Rect::new(p.x, p.y, 0., 0.);
        bounds = Some(bounds.map_or(q, |old| old.union(&q)));
    }
    bounds.unwrap_or_default()
}

fn view_map(element: &ElementData, v: Rect, r: Rect) -> Matrix {
    use svgtypes::Align::*;
    if v.width <= 0. || v.height <= 0. {
        return Matrix::scale(0., 0.);
    }
    let (mut sx, mut sy) = (r.width / v.width, r.height / v.height);
    let aspect = element
        .attr("preserveAspectRatio")
        .and_then(|s| s.parse::<svgtypes::AspectRatio>().ok())
        .unwrap_or_default();
    if aspect.align != None {
        let scale = if aspect.slice { sx.max(sy) } else { sx.min(sy) };
        sx = scale;
        sy = scale;
    }
    let ax = match aspect.align {
        XMaxYMin | XMaxYMid | XMaxYMax => 1.,
        XMidYMin | XMidYMid | XMidYMax => 0.5,
        _ => 0.,
    };
    let ay = match aspect.align {
        XMinYMax | XMidYMax | XMaxYMax => 1.,
        XMinYMid | XMidYMid | XMaxYMid => 0.5,
        _ => 0.,
    };
    Matrix::new(
        sx,
        0.,
        0.,
        sy,
        r.x - v.x * sx + ax * (r.width - v.width * sx),
        r.y - v.y * sy + ay * (r.height - v.height * sy),
    )
}

impl LayoutTree {
    pub fn svg_bounds(&self, id: NodeId, stroke: bool) -> Option<Rect> {
        let item = self.graphics.get(&id)?;
        let mut r = item.bounds;
        if stroke && item.stroke > 0. {
            let s = item.stroke * 0.5;
            r = Rect::new(r.x - s, r.y - s, r.width + 2. * s, r.height + 2. * s);
        }
        Some(r)
    }

    pub(crate) fn svg_client_rects(&self, id: NodeId) -> Option<Vec<Rect>> {
        let item = self.graphics.get(&id)?;
        let origin = self.content_box(item.owner);
        let r = map_rect(item.transform, item.bounds).translate(origin.x, origin.y);
        Some(self.fragment_rects(item.owner, r, false))
    }

    /// DOM boundaries use UTF-16 in a single text node. Parley clusters
    /// use bytes in the concatenated direct text of the SVG text element.
    pub(crate) fn svg_text_rects(
        &self,
        dom: &Dom,
        node: NodeId,
        start: u32,
        end: u32,
    ) -> Option<Vec<Rect>> {
        let parent = dom.parent(node)?;
        let item = self.graphics.get(&parent)?;
        if item.text.is_empty() {
            return None;
        }
        let raw = dom.node(node).as_text()?;
        let base: usize = dom
            .children(parent)
            .take_while(|&n| n != node)
            .filter_map(|n| dom.node(n).as_text())
            .map(|s| s.len())
            .sum();
        let boundary = |offset: u32, upper: bool| {
            let mut pos = 0;
            for (i, c) in raw.char_indices() {
                if pos == offset {
                    return base + i;
                }
                pos += c.len_utf16() as u32;
                if pos > offset {
                    return base + i + if upper { c.len_utf8() } else { 0 };
                }
            }
            base + raw.len()
        };
        let lo = boundary(start, false);
        let hi = boundary(end, start < end);
        let mut bounds: Option<Rect> = None;
        for cluster in &item.text {
            let mut r = cluster.rect;
            if lo == hi {
                if lo < cluster.span.start || lo > cluster.span.end {
                    continue;
                }
                if (lo == cluster.span.end) != cluster.rtl {
                    r.x = r.right();
                }
                r.width = 0.;
                bounds = Some(r);
                break;
            }
            if cluster.span.start < hi && cluster.span.end > lo {
                bounds = Some(bounds.map_or(r, |prev| prev.union(&r)));
            }
        }
        let origin = self.content_box(item.owner);
        let r = map_rect(item.transform, bounds?).translate(origin.x, origin.y);
        Some(self.fragment_rects(item.owner, r, false))
    }

    pub(crate) fn svg_hits(
        &self,
        dom: &Dom,
        root: NodeId,
        rect: Rect,
        x: f32,
        y: f32,
    ) -> Vec<NodeId> {
        let mut hits = Vec::new();
        for id in dom.descendants(root) {
            let Some(g) = self.graphics.get(&id) else {
                continue;
            };
            if !g.pointer {
                continue;
            }
            let Some(inverse) = g.transform.inverse() else {
                continue;
            };
            let p = inverse.transform_point(euclid::point2(x - rect.x, y - rect.y));
            let (x, y) = (p.x, p.y);
            let Some(e) = dom.element(id) else { continue };
            let Some(r) = self.svg_bounds(id, true) else {
                continue;
            };
            let tag = &*e.name.local;
            if !r.contains(x, y) {
                continue;
            }
            let hit = match tag {
                "circle" | "ellipse" => {
                    let center = (r.x + r.width * 0.5, r.y + r.height * 0.5);
                    let outside = ((x - center.0) / r.width).hypot((y - center.1) / r.height) > 0.5;
                    let iw = r.width - 2. * g.stroke;
                    let ih = r.height - 2. * g.stroke;
                    !outside
                        && (g.fill
                            || (g.stroke > 0.
                                && (iw <= 0.
                                    || ih <= 0.
                                    || ((x - center.0) / iw).hypot((y - center.1) / ih) >= 0.5)))
                }
                "line" => {
                    let at = |key: &str, basis| {
                        e.attr(key)
                            .and_then(|s| length(s, basis, 16.))
                            .unwrap_or(0.)
                    };
                    let ax = at("x1", g.viewport.width);
                    let ay = at("y1", g.viewport.height);
                    let dx = at("x2", g.viewport.width) - ax;
                    let dy = at("y2", g.viewport.height) - ay;
                    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                    (x - ax - t * dx).hypot(y - ay - t * dy) <= g.stroke * 0.5
                }
                "path" => e
                    .attr("d")
                    .and_then(|v| BezPath::from_svg(v).ok())
                    .is_some_and(|path| {
                        use kurbo::ParamCurveNearest;
                        let p = kurbo::Point::new(x as f64, y as f64);
                        (g.fill && path.winding(p) != 0)
                            || (g.stroke > 0.
                                && path.segments().any(|segment| {
                                    segment.nearest(p, 0.05).distance_sq
                                        <= (0.5 * f64::from(g.stroke)).powi(2)
                                }))
                    }),
                "rect" if !g.fill => {
                    g.stroke > 0.
                        && (x < r.x + g.stroke
                            || y < r.y + g.stroke
                            || x >= r.right() - g.stroke
                            || y >= r.bottom() - g.stroke)
                }
                _ => true,
            };
            if hit {
                hits.push(id);
            }
        }
        hits.reverse();
        hits
    }

    pub(crate) fn collect_graphics(&mut self, dom: &Dom, styles: &StyleEngine) {
        use style::values::specified::ui::PointerEvents;
        for (owner, b) in &self.boxes {
            if b.kind != super::BoxKind::Replaced {
                continue;
            }
            let Some(root) = b.node else { continue };
            let Some(element) = dom.element(root) else {
                continue;
            };
            if element.name.ns != ns!(svg) || &*element.name.local != "svg" {
                continue;
            }
            let content = self.content_box(owner);
            let physical = Rect::new(0., 0., content.width, content.height);
            let view = viewport(element, physical);
            let initial = view_map(element, view, physical);
            self.graphics.insert(
                root,
                Graphic {
                    owner,
                    bounds: Rect::default(),
                    transform: initial,
                    viewport: view,
                    stroke: 0.,
                    fill: false,
                    pointer: false,
                    group: true,
                    text: Vec::new(),
                },
            );
            let mut nodes = Vec::new();
            for id in dom.descendants(root) {
                let Some(el) = dom.element(id) else { continue };
                let name = &*el.name.local;
                if matches!(
                    name,
                    "defs"
                        | "clipPath"
                        | "mask"
                        | "pattern"
                        | "symbol"
                        | "marker"
                        | "filter"
                        | "style"
                        | "script"
                        | "title"
                ) {
                    continue;
                }
                let Some(parent) = dom.parent(id) else {
                    continue;
                };
                let Some(group) = self.graphics.get(&parent) else {
                    continue;
                };
                let Some(style) = styles.primary_style(id) else {
                    continue;
                };
                if style.clone_display().is_none() {
                    continue;
                }
                let mut view = group.viewport;
                let mut transform = group.transform;
                let em = style.clone_font_size().used_size().px();
                let local = local_transform(dom, id, view, &style).unwrap_or_else(Matrix::identity);
                transform = local.then(&transform);
                let mut box_bounds = geometry(el, view, em);
                let mut group_box = false;
                let mut text = Vec::new();
                let pointer = style.get_inherited_ui().pointer_events;
                let mut enabled = pointer != PointerEvents::None
                    && style.get_inherited_box().visibility
                        == style::computed_values::visibility::T::Visible
                    && el.attr("pointer-events") != Some("none");
                match name {
                    "g" | "a" | "switch" => {
                        enabled &= pointer == PointerEvents::BoundingBox;
                        group_box = true;
                    }
                    "svg" => {
                        let port = box_bounds.unwrap_or_default();
                        view = viewport(el, Rect::new(0., 0., port.width, port.height));
                        transform = view_map(el, view, port).then(&transform);
                        box_bounds = Some(view);
                    }
                    "text" | "tspan" | "textPath" => {
                        let coord = |key: &str, base: f32| {
                            std::iter::once(id)
                                .chain(dom.ancestors(id).take_while(|&p| p != root))
                                .find_map(|p| {
                                    let raw = dom
                                        .attr(p, key)?
                                        .split(|c: char| c.is_ascii_whitespace() || c == ',')
                                        .next()?;
                                    length(raw, base, em)
                                })
                                .unwrap_or(0.)
                        };
                        let mut x = coord("x", view.width);
                        let mut y = coord("y", view.height);
                        if name == "textPath" {
                            if let Some(link) = el
                                .attr("href")
                                .or_else(|| el.attr_ns(&ns!(xlink), "href"))
                                .and_then(|s| s.strip_prefix('#'))
                                && let Some(path) = dom
                                    .descendants(root)
                                    .find(|&p| dom.attr(p, "id") == Some(link))
                                && let Some(bounds) = geometry(dom.element(path).unwrap(), view, em)
                            {
                                x = bounds.x;
                                y = bounds.y;
                            }
                        }
                        let value = dom
                            .children(id)
                            .filter_map(|n| dom.node(n).as_text())
                            .collect::<String>();
                        if !value.trim().is_empty() {
                            let layout = crate::inline::shape_label(
                                &style,
                                &value,
                                None,
                                self.fonts.clone(),
                            );
                            let metrics = layout
                                .lines()
                                .next()
                                .map(|line| (line.metrics().ascent, line.metrics().descent))
                                .unwrap_or((em * 0.8, em * 0.2));
                            box_bounds = Some(Rect::new(
                                x,
                                y - metrics.0,
                                layout.full_width(),
                                metrics.0 + metrics.1,
                            ));
                            for line in layout.lines() {
                                for item in line.items() {
                                    let parley::PositionedLayoutItem::GlyphRun(run) = item else {
                                        continue;
                                    };
                                    let mut left = x + run.offset();
                                    for cluster in run.run().visual_clusters() {
                                        let width = cluster.advance();
                                        text.push(TextCluster {
                                            span: cluster.text_range(),
                                            rect: Rect::new(
                                                left,
                                                y - metrics.0,
                                                width,
                                                metrics.0 + metrics.1,
                                            ),
                                            rtl: cluster.is_rtl(),
                                        });
                                        left += width;
                                    }
                                }
                            }
                        } else {
                            enabled = false;
                            group_box = true;
                        }
                    }
                    _ if el.is_html()
                        && dom
                            .local_name(parent)
                            .is_some_and(|v| &**v == "foreignObject") =>
                    {
                        let w = match style.clone_width() {
                            Size::LengthPercentage(w) => {
                                w.0.resolve(Length::new(group.bounds.width)).px()
                            }
                            _ => group.bounds.width,
                        };
                        let h = match style.clone_height() {
                            Size::LengthPercentage(h) => {
                                h.0.resolve(Length::new(group.bounds.height)).px()
                            }
                            _ => group.bounds.height,
                        };
                        box_bounds = Some(Rect::new(group.bounds.x, group.bounds.y, w, h));
                    }
                    _ => {}
                }
                if box_bounds.is_none() && !group_box {
                    continue;
                }
                let stroke = if matches!(style.clone_stroke().kind, SVGPaintKind::None) {
                    0.
                } else {
                    stroke_width(&style, view)
                };
                nodes.push((id, parent));
                self.graphics.insert(
                    id,
                    Graphic {
                        owner,
                        bounds: box_bounds.unwrap_or_default(),
                        transform,
                        viewport: view,
                        stroke,
                        fill: match pointer {
                            PointerEvents::Stroke | PointerEvents::Visiblestroke => false,
                            PointerEvents::Auto
                            | PointerEvents::Painted
                            | PointerEvents::Visiblepainted => {
                                !matches!(style.clone_fill().kind, SVGPaintKind::None)
                            }
                            _ => true,
                        },
                        pointer: enabled,
                        group: group_box,
                        text,
                    },
                );
            }
            let mut populated = std::collections::HashSet::new();
            for (id, parent) in nodes.into_iter().rev() {
                let node = &self.graphics[&id];
                if node.group && !populated.contains(&id) {
                    continue;
                }
                let p = &self.graphics[&parent];
                if !p.group {
                    continue;
                }
                let Some(inverse) = p.transform.inverse() else {
                    continue;
                };
                let bounds = map_rect(node.transform.then(&inverse), node.bounds);
                if let Some(parent_box) = self.graphics.get_mut(&parent) {
                    parent_box.bounds = if populated.insert(parent) {
                        bounds
                    } else {
                        parent_box.bounds.union(&bounds)
                    };
                }
            }
        }
    }
}
/// SVG text positions are user coordinates. Resolve per-character
/// coordinates before converting the closest glyph edge to a DOM offset.
pub fn text_offset(
    tree: &LayoutTree,
    dom: &Dom,
    styles: &StyleEngine,
    root: NodeId,
    rect: Rect,
    x: f32,
    y: f32,
) -> Option<(NodeId, u32)> {
    if rect.width <= 0. || rect.height <= 0. {
        return None;
    }
    let view = viewport(
        dom.element(root)?,
        Rect::new(0., 0., rect.width, rect.height),
    );
    let x = view.x + (x - rect.x) * view.width / rect.width;
    let y = view.y + (y - rect.y) * view.height / rect.height;
    let mut found = None;
    for id in dom.descendants(root) {
        let Some(el) = dom.element(id) else { continue };
        if !matches!(&*el.name.local, "text" | "tspan") {
            continue;
        }
        let Some(style) = styles.primary_style(id) else {
            continue;
        };
        let em = style.clone_font_size().used_size().px();
        let values = |attribute: &str, basis: f32| {
            el.attr(attribute)
                .unwrap_or_default()
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter_map(|t| length(t, basis, em))
                .collect::<Vec<_>>()
        };
        let xs = values("x", view.width);
        let ys = values("y", view.height);
        let dx = values("dx", view.width);
        let dy = values("dy", view.height);
        let (mut n, mut pen_x, mut pen_y) = (0, 0., 0.);
        for child in dom.children(id) {
            let Some(text) = dom.node(child).as_text() else {
                continue;
            };
            let layout = tree.control_text(&style, text, None);
            let mut offset = 0;
            for line in layout.lines() {
                for item in line.items() {
                    let catpaw_text::parley::PositionedLayoutItem::GlyphRun(run) = item else {
                        continue;
                    };
                    let metrics = run.run().metrics();
                    for cluster in run.run().clusters() {
                        pen_x =
                            xs.get(n).copied().unwrap_or(pen_x) + dx.get(n).copied().unwrap_or(0.);
                        pen_y =
                            ys.get(n).copied().unwrap_or(pen_y) + dy.get(n).copied().unwrap_or(0.);
                        let width = cluster.advance();
                        let unit = text
                            .get(cluster.text_range())
                            .unwrap_or_default()
                            .encode_utf16()
                            .count() as u32;
                        if x >= pen_x
                            && x <= pen_x + width
                            && y >= pen_y - metrics.ascent
                            && y <= pen_y + metrics.descent
                        {
                            let end = (x - pen_x >= width * 0.5) ^ cluster.is_rtl();
                            found = Some((child, offset + if end { unit } else { 0 }));
                        }
                        offset += unit;
                        n += 1;
                        pen_x += width;
                    }
                }
            }
        }
    }
    found
}
