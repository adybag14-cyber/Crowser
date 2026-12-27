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
        let diag = view.width.hypot(view.height) * std::f32::consts::FRAC_1_SQRT_2;
        let stroke_width = match style.clone_stroke_width() {
            SVGWidth::LengthPercentage(v) => v.0.resolve(Length::new(diag)).px(),
            _ => 1.,
        };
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
        let m = LayoutTree::transform_about(&style, reference, |_| None)?;
        let mut v = [m.m11, m.m12, m.m21, m.m22, m.m41, m.m42];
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

/// Hit test basic SVG graphics in the inline viewport's user space.
pub fn shape_at(dom: &Dom, root: NodeId, rect: Rect, x: f32, y: f32) -> Option<NodeId> {
    shapes_at(dom, root, rect, x, y).into_iter().next()
}

pub fn shapes_at(dom: &Dom, root: NodeId, rect: Rect, x: f32, y: f32) -> Vec<NodeId> {
    if rect.width <= 0. || rect.height <= 0. {
        return Vec::new();
    }
    let Some(el) = dom.element(root) else {
        return Vec::new();
    };
    let view = viewport(el, Rect::new(0., 0., rect.width, rect.height));
    let x = view.x + (x - rect.x) * view.width / rect.width;
    let y = view.y + (y - rect.y) * view.height / rect.height;
    let mut hits: Vec<_> = dom
        .descendants(root)
        .filter(|&id| {
            let Some(element) = dom.element(id) else {
                return false;
            };
            if element.name.ns != ns!(svg) || element.attr("pointer-events") == Some("none") {
                return false;
            }
            let Some(bounds) = geometry(element, view, 16.) else {
                return false;
            };
            if !bounds.contains(x, y) {
                return false;
            }
            match &*element.name.local {
                "ellipse" | "circle" => {
                    ((x - bounds.x) / bounds.width - 0.5)
                        .hypot((y - bounds.y) / bounds.height - 0.5)
                        <= 0.5
                }
                "path" => element
                    .attr("d")
                    .and_then(|d| BezPath::from_svg(d).ok())
                    .is_some_and(|p| p.winding(kurbo::Point::new(x as f64, y as f64)) != 0),
                "rect" | "image" | "foreignObject" | "use" => true,
                _ => false,
            }
        })
        .collect();
    hits.reverse();
    hits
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
