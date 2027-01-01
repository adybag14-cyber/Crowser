//! Resolve CSS transforms on inline SVG before rasterization. A standalone
//! SVG renderer cannot see stylesheets outside the SVG subtree. Resolve both
//! percentage translations and origins in the element's own reference box.
use super::{LayoutTree, Rect, query};
use catpaw_dom::serialize::SvgFrame;
use catpaw_dom::{Dom, ElementData, NodeId, ns};
use catpaw_style::StyleEngine;
use kurbo::{BezPath, Shape};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::{Rc, Weak};
use style::values::computed::basic_shape::{BasicShape, ClipPath, ShapeRadius};
use style::values::computed::{Length, SVGPaintKind, SVGWidth, Size, TransformBox};
use style::values::generics::basic_shape::{FillRule, ShapeBox, ShapeGeometryBox};
use svgtypes::{LengthUnit, ViewBox};

// A decoded SVG may have a ratio without dimensions, or dimensions
// without a ratio. The raster size callback cannot represent either.
// The page owns this supplementary table. Layout borrows it by document
// identity, including when several child realms share an event loop.
pub struct ImageSizes {
    // Identity only. Never dereference this key, even on drop.
    key: *const Dom,
    entries: RefCell<HashMap<NodeId, super::Intrinsic>>,
}

thread_local! {
    static SIZES: RefCell<HashMap<*const Dom, Weak<ImageSizes>>> = RefCell::default();
}

impl ImageSizes {
    pub fn new(dom: &Rc<RefCell<Dom>>) -> Rc<Self> {
        let sizes = Rc::new(Self {
            key: dom.as_ptr(),
            entries: RefCell::default(),
        });
        SIZES.with_borrow_mut(|tables| {
            tables.insert(dom.as_ptr(), Rc::downgrade(&sizes));
        });
        sizes
    }

    fn for_document(dom: &Dom) -> Option<Rc<Self>> {
        SIZES.with_borrow(|tables| tables.get(&std::ptr::from_ref(dom))?.upgrade())
    }

    pub fn insert(&self, node: NodeId, size: super::Intrinsic) {
        self.entries.borrow_mut().insert(node, size);
    }

    pub fn remove(&self, node: NodeId) {
        self.entries.borrow_mut().remove(&node);
    }
}

impl Drop for ImageSizes {
    fn drop(&mut self) {
        let _ = SIZES.try_with(|tables| {
            let mut tables = tables.borrow_mut();
            if tables
                .get(&self.key)
                .is_some_and(|w| std::ptr::eq(w.as_ptr(), self))
            {
                tables.remove(&self.key);
            }
        });
    }
}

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

fn viewport_length(raw: &str, screen: super::Viewport) -> Option<f32> {
    let value = raw.trim().to_ascii_lowercase();
    let split = value.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = value.split_at(split);
    let size = match unit {
        "vw" | "svw" | "lvw" | "dvw" => screen.width,
        "vh" | "svh" | "lvh" | "dvh" => screen.height,
        "vmin" | "svmin" | "lvmin" | "dvmin" => screen.width.min(screen.height),
        "vmax" | "svmax" | "lvmax" | "dvmax" => screen.width.max(screen.height),
        _ => return None,
    };
    let result = number.parse::<f32>().ok()? * size / 100.;
    result.is_finite().then_some(result)
}

fn geometry(element: &ElementData, view: Rect, em: f32, screen: super::Viewport) -> Option<Rect> {
    let attr = |name: &str, base| {
        element
            .attr(name)
            .and_then(|s| length(s, base, em).or_else(|| viewport_length(s, screen)))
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
    screen: super::Viewport,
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
            let mut rect = geometry(element, view, em, screen).or_else(|| {
                dom.children(id)
                    .filter_map(|child| geometry(dom.element(child)?, view, em, screen))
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
pub fn image(
    dom: &Dom,
    styles: &StyleEngine,
    root: NodeId,
    width: f32,
    height: f32,
    screen: super::Viewport,
) -> String {
    image_at(dom, styles, root, width, height, screen, None)
}

pub fn image_at(
    dom: &Dom,
    styles: &StyleEngine,
    root: NodeId,
    width: f32,
    height: f32,
    screen: super::Viewport,
    frame: Option<&SvgFrame>,
) -> String {
    let view = frame
        .and_then(|f| f.element(dom, root))
        .or_else(|| dom.element(root))
        .map_or(Rect::default(), |e| {
            viewport(e, Rect::new(0., 0., width, height))
        });
    let resolve = |id| -> Option<String> {
        let element = frame
            .and_then(|f| f.element(dom, id))
            .or_else(|| dom.element(id))?;
        if element.name.ns != ns!(svg) {
            return None;
        }
        let style = styles.primary_style(id)?;
        let mut css = String::new();
        if id != root {
            for attr in [
                "x", "y", "width", "height", "cx", "cy", "r", "rx", "ry", "x1", "y1", "x2", "y2",
            ] {
                if let Some(px) = element.attr(attr).and_then(|v| viewport_length(v, screen)) {
                    let _ = write!(css, "{attr}:{px}px;");
                }
            }
        }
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
        if let Some(fragment) = clip_fragment(dom, &style) {
            let _ = write!(css, "clip-path:url(#{fragment});");
        } else if element.attr("clip-path").is_some()
            && matches!(
                style.get_svg().clip_path,
                style::values::computed::basic_shape::ClipPath::None
            )
        {
            css.push_str("clip-path:none;");
        }
        if !query::transformed(&style) && element.attr("transform").is_none() {
            return (!css.is_empty()).then_some(css);
        }
        if id == root {
            return Some("transform:matrix(1,0,0,1,0,0);transform-origin:0 0".into());
        }
        let m = local_transform(dom, id, view, &style, screen)?;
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
    let presented = |id| {
        let mut css = resolve(id);
        if let Some(f) = frame {
            for property in [
                "fill",
                "stroke",
                "color",
                "opacity",
                "fill-opacity",
                "stroke-opacity",
                "stroke-width",
                "transform",
                "visibility",
                "display",
                "stop-color",
                "stop-opacity",
                "flood-color",
                "flood-opacity",
            ] {
                if let Some(value) = f.value(id, property) {
                    let out = css.get_or_insert_with(String::new);
                    if !out.is_empty() && !out.ends_with(';') {
                        out.push(';');
                    }
                    let _ = write!(out, "{property}:{value};");
                }
            }
        }
        css
    };
    catpaw_dom::serialize::svg_image_at(dom, root, width, height, &presented, frame)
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
    hit_fill: bool,
    hit_stroke: f32,
    hit_bbox: bool,
    pointer: bool,
    group: bool,
    text: Vec<TextCluster>,
    clip: Option<NodeId>,
    clip_style: Option<Box<ClipPath>>,
    stroke_box: Rect,
}

/// Convert the selected face's outline to local SVG user coordinates.
struct ClipPen {
    path: BezPath,
    x: f32,
    y: f32,
}
impl ClipPen {
    fn point(&self, x: f32, y: f32) -> kurbo::Point {
        kurbo::Point::new(f64::from(self.x + x), f64::from(self.y - y))
    }
}
impl catpaw_text::skrifa::outline::OutlinePen for ClipPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.point(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.point(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to(self.point(x1, y1), self.point(x, y));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path
            .curve_to(self.point(x1, y1), self.point(x2, y2), self.point(x, y));
    }
    fn close(&mut self) {
        self.path.close_path();
    }
}

struct TextCluster {
    span: std::ops::Range<usize>,
    rect: Rect,
    rtl: bool,
}

/// Only same-document fragments participate in the inline SVG scene.
fn clip_fragment(dom: &Dom, style: &style::properties::ComputedValues) -> Option<String> {
    let style::values::computed::basic_shape::ClipPath::Url(url) = &style.get_svg().clip_path
    else {
        return None;
    };
    let (base, fragment) = url.resource_reference()?.split_once('#')?;
    if !base.is_empty() && Some(base) != dom.url()?.as_str().split('#').next() {
        return None;
    }
    (!fragment.is_empty()
        && fragment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')))
    .then(|| fragment.to_owned())
}

fn find_clip(dom: &Dom, root: NodeId, name: &str) -> Option<NodeId> {
    dom.descendants(root).find(|&node| {
        dom.attr(node, "id") == Some(name)
            && dom.local_name(node).is_some_and(|n| &**n == "clipPath")
    })
}

/// Resolve CSS shape() into absolute path commands in local CSS pixels.
/// Both the hit tester and rasterizer use the same endpoints. The SVG
/// parsers then expand reflected Béziers and elliptical arcs.
pub fn shape_path(
    shape: &style::values::computed::basic_shape::Shape,
    width: f32,
    height: f32,
) -> String {
    use style::values::computed::basic_shape::{
        AxisEndPoint, CommandEndPoint, ControlPoint, ShapeCommand as Command,
    };
    use style::values::computed::{LengthPercentage, Position};
    use style::values::generics::basic_shape::{
        AxisPosition, AxisPositionKeyword as Key, ControlReference,
    };
    let resolve = |v: &LengthPercentage, basis: f32| v.resolve(Length::new(basis)).px();
    let position = |p: &Position| (resolve(&p.horizontal, width), resolve(&p.vertical, height));
    let endpoint = |point: &CommandEndPoint, start: (f32, f32)| match point {
        CommandEndPoint::ToPosition(pos) => position(pos),
        CommandEndPoint::ByCoordinate(pair) => (
            start.0 + resolve(&pair.x, width),
            start.1 + resolve(&pair.y, height),
        ),
    };
    let axis = |point: &AxisEndPoint, start: f32, extent: f32| match point {
        AxisEndPoint::ToPosition(AxisPosition::LengthPercent(v)) => resolve(v, extent),
        AxisEndPoint::ToPosition(AxisPosition::Keyword(keyword)) => match keyword {
            Key::Center => extent * 0.5,
            Key::Left | Key::Top | Key::XStart | Key::YStart => 0.,
            Key::Right | Key::Bottom | Key::XEnd | Key::YEnd => extent,
        },
        AxisEndPoint::ByCoordinate(v) => start + resolve(v, extent),
    };
    let control = |point: &ControlPoint, start: (f32, f32), end: (f32, f32)| match point {
        ControlPoint::Absolute(pos) => position(pos),
        ControlPoint::Relative(control) => {
            let (x, y) = match control.reference {
                ControlReference::Origin => (0., 0.),
                ControlReference::Start => start,
                ControlReference::End => end,
            };
            (
                x + resolve(&control.coord.x, width),
                y + resolve(&control.coord.y, height),
            )
        }
    };
    let mut path = String::new();
    let mut at = (0., 0.);
    let mut origin = at;
    for cmd in shape.commands() {
        match cmd {
            Command::Move { point } | Command::Line { point } | Command::SmoothQuad { point } => {
                at = endpoint(point, at);
                let op = match cmd {
                    Command::Move { .. } => {
                        origin = at;
                        'M'
                    }
                    Command::SmoothQuad { .. } => 'T',
                    _ => 'L',
                };
                let _ = write!(path, "{op}{} {} ", at.0, at.1);
            }
            Command::HLine { x } => {
                at.0 = axis(x, at.0, width);
                let _ = write!(path, "H{} ", at.0);
            }
            Command::VLine { y } => {
                at.1 = axis(y, at.1, height);
                let _ = write!(path, "V{} ", at.1);
            }
            Command::CubicCurve {
                point,
                control1,
                control2,
            } => {
                let end = endpoint(point, at);
                let (a, b) = control(control1, at, end);
                let (c, d) = control(control2, at, end);
                let _ = write!(path, "C{a} {b} {c} {d} {} {} ", end.0, end.1);
                at = end;
            }
            Command::QuadCurve {
                point,
                control1: cp,
            }
            | Command::SmoothCubic {
                point,
                control2: cp,
            } => {
                let end = endpoint(point, at);
                let (a, b) = control(cp, at, end);
                let op = if matches!(cmd, Command::QuadCurve { .. }) {
                    'Q'
                } else {
                    'S'
                };
                let _ = write!(path, "{op}{a} {b} {} {} ", end.0, end.1);
                at = end;
            }
            Command::Arc {
                point,
                radii,
                arc_sweep,
                arc_size,
                rotate,
            } => {
                at = endpoint(point, at);
                let (rx, ry) = if let Some(y) = radii.ry.as_ref() {
                    (resolve(&radii.rx, width), resolve(y, height))
                } else {
                    let r = resolve(
                        &radii.rx,
                        width.hypot(height) * std::f32::consts::FRAC_1_SQRT_2,
                    );
                    (r, r)
                };
                let _ = write!(
                    path,
                    "A{rx} {ry} {} {} {} {} {} ",
                    rotate.degrees(),
                    *arc_size as u8,
                    *arc_sweep as u8,
                    at.0,
                    at.1
                );
            }
            Command::Close => {
                at = origin;
                path.push_str("Z ");
            }
        }
    }
    path
}

/// Resolve CSS clip coordinates in the selected box's local coordinate space.
fn shape_contains(shape: &BasicShape, r: Rect, x: f32, y: f32) -> bool {
    use style::values::computed::{LengthPercentage, Position};
    use style::values::generics::basic_shape::GenericPathOrShapeFunction;
    use style::values::generics::position::PositionOrAuto;
    let (x, y, w, h) = (x - r.x, y - r.y, r.width, r.height);
    let px = |v: &LengthPercentage| v.resolve(Length::new(w)).px();
    let py = |v: &LengthPercentage| v.resolve(Length::new(h)).px();
    let center = |p: &PositionOrAuto<Position>| match p {
        PositionOrAuto::Auto => (w * 0.5, h * 0.5),
        PositionOrAuto::Position(p) => (px(&p.horizontal), py(&p.vertical)),
    };
    let radius = |r: &ShapeRadius, at: f32, extent: f32, basis: f32| match r {
        ShapeRadius::Length(v) => v.0.resolve(Length::new(basis)).px(),
        ShapeRadius::ClosestSide | ShapeRadius::ClosestCorner => at.abs().min((extent - at).abs()),
        ShapeRadius::FarthestSide | ShapeRadius::FarthestCorner => {
            at.abs().max((extent - at).abs())
        }
    };
    let contains = |path: &BezPath, rule| {
        let n = path.winding(kurbo::Point::new(x as f64, y as f64));
        if rule == FillRule::Evenodd {
            n % 2 != 0
        } else {
            n != 0
        }
    };
    match shape {
        BasicShape::Rect(inset) => {
            let (l, t, right, bottom) = (
                px(&inset.rect.3),
                py(&inset.rect.0),
                w - px(&inset.rect.1),
                h - py(&inset.rect.2),
            );
            if x < l || y < t || x >= right || y >= bottom {
                return false;
            }
            let corners = &inset.round;
            let width = Length::new(right - l);
            let height = Length::new(bottom - t);
            for (corner, dx, dy) in [
                (&corners.top_left, x - l, y - t),
                (&corners.top_right, right - x, y - t),
                (&corners.bottom_left, x - l, bottom - y),
                (&corners.bottom_right, right - x, bottom - y),
            ] {
                let rx = corner
                    .0
                    .width()
                    .0
                    .resolve(width)
                    .px()
                    .min((right - l) * 0.5);
                let ry = corner
                    .0
                    .height()
                    .0
                    .resolve(height)
                    .px()
                    .min((bottom - t) * 0.5);
                if dx < rx && dy < ry && (1. - dx / rx).hypot(1. - dy / ry) > 1. {
                    return false;
                }
            }
            true
        }
        BasicShape::Circle(circle) => {
            let (cx, cy) = center(&circle.position);
            let basis = w.hypot(h) * std::f32::consts::FRAC_1_SQRT_2;
            let a = radius(&circle.radius, cx, w, basis);
            let b = radius(&circle.radius, cy, h, basis);
            let r = match circle.radius {
                ShapeRadius::ClosestCorner | ShapeRadius::FarthestCorner => a.hypot(b),
                ShapeRadius::FarthestSide => a.max(b),
                _ => a.min(b),
            };
            r > 0. && (cx - x).hypot(cy - y) <= r
        }
        BasicShape::Ellipse(ellipse) => {
            let (cx, cy) = center(&ellipse.position);
            let rx = radius(&ellipse.semiaxis_x, cx, w, w);
            let ry = radius(&ellipse.semiaxis_y, cy, h, h);
            rx > 0. && ry > 0. && ((x - cx) / rx).hypot((y - cy) / ry) <= 1.
        }
        BasicShape::Polygon(poly) => {
            if poly.coordinates.len() < 3 {
                return false;
            }
            let mut path = BezPath::new();
            for (i, p) in poly.coordinates.iter().enumerate() {
                let point = (px(&p.0) as f64, py(&p.1) as f64);
                if i == 0 {
                    path.move_to(point)
                } else {
                    path.line_to(point)
                }
            }
            path.close_path();
            contains(&path, poly.fill)
        }
        BasicShape::PathOrShape(GenericPathOrShapeFunction::Path(p)) => {
            let mut data = String::new();
            p.path
                .to_css(&mut style_traits::CssWriter::new(&mut data), false)
                .is_ok()
                && BezPath::from_svg(&data)
                    .ok()
                    .is_some_and(|path| contains(&path, p.fill))
        }
        BasicShape::PathOrShape(GenericPathOrShapeFunction::Shape(commands)) => {
            BezPath::from_svg(&shape_path(commands, w, h))
                .ok()
                .is_some_and(|path| contains(&path, commands.fill))
        }
    }
}

fn css_clip_contains(
    clip: &ClipPath,
    reference: impl FnOnce(&ShapeGeometryBox) -> Rect,
    x: f32,
    y: f32,
) -> bool {
    match clip {
        ClipPath::Box(b) => reference(b).contains(x, y),
        ClipPath::Shape(shape, b) => shape_contains(shape, reference(b), x, y),
        _ => true,
    }
}

impl LayoutTree {
    pub(crate) fn point_in_css_clip(
        &self,
        dom: &Dom,
        id: super::BoxId,
        rect: Rect,
        x: f32,
        y: f32,
    ) -> bool {
        let style = &self.get(id).style;
        let clip = &style.get_svg().clip_path;
        if matches!(clip, ClipPath::None) {
            return true;
        }
        if let ClipPath::Url(_) = clip {
            let Some(target) =
                clip_fragment(dom, style).and_then(|name| find_clip(dom, dom.document(), &name))
            else {
                return true;
            };
            let bounds = Rect::new(0., 0., rect.width, rect.height);
            return clip_contains(
                dom,
                dom.document(),
                target,
                (bounds, bounds),
                &self.clip_text,
                (x - rect.x, y - rect.y),
                0,
            );
        }
        css_clip_contains(
            clip,
            |b| match b {
                ShapeGeometryBox::ShapeBox(ShapeBox::ContentBox) | ShapeGeometryBox::FillBox => {
                    self.content_box(id)
                }
                ShapeGeometryBox::ShapeBox(ShapeBox::PaddingBox) => self.padding_box(id),
                ShapeGeometryBox::ShapeBox(ShapeBox::MarginBox) => self.margin_box(id),
                _ => rect,
            },
            x,
            y,
        )
    }
}

fn local_clip_point(el: &ElementData, x: f32, y: f32) -> Option<(f32, f32)> {
    let Some(raw) = el.attr("transform") else {
        return Some((x, y));
    };
    let Ok(t) = raw.parse::<svgtypes::Transform>() else {
        return Some((x, y));
    };
    let m = Matrix::new(
        t.a as f32, t.b as f32, t.c as f32, t.d as f32, t.e as f32, t.f as f32,
    );
    let p = m.inverse()?.transform_point(euclid::point2(x, y));
    Some((p.x, p.y))
}

/// A clip is the union of the filled silhouettes of its children. Stroke
/// and pointer-events on the clipping geometry do not affect this test.
fn clip_contains(
    dom: &Dom,
    root: NodeId,
    clip: NodeId,
    boxes: (Rect, Rect),
    glyphs: &std::collections::HashMap<NodeId, Vec<BezPath>>,
    point: (f32, f32),
    depth: u8,
) -> bool {
    if depth >= 16 {
        return false;
    }
    let (mut x, mut y) = point;
    let (bounds, mut viewport) = boxes;
    let Some(element) = dom.element(clip) else {
        return true;
    };
    // Nested clip paths are intersected in the referencing coordinate
    // system. Cyclic references cannot grow the native call stack.
    if let Some(name) = element
        .attr("clip-path")
        .map(str::trim)
        .and_then(|v| v.strip_prefix("url(#"))
        .and_then(|v| v.strip_suffix(')'))
        && let Some(next) = find_clip(dom, root, name)
        && !clip_contains(dom, root, next, boxes, glyphs, point, depth + 1)
    {
        return false;
    }
    if element.attr("clipPathUnits") == Some("objectBoundingBox") {
        let b = bounds;
        if b.width <= 0. || b.height <= 0. {
            return false;
        }
        x = (x - b.x) / b.width;
        y = (y - b.y) / b.height;
        viewport = Rect::new(0., 0., 1., 1.);
    }
    let Some((x, y)) = local_clip_point(element, x, y) else {
        return false;
    };
    dom.child_elements(clip).any(|id| {
        let Some(mut el) = dom.element(id) else {
            return false;
        };
        let Some((mut x, mut y)) = local_clip_point(el, x, y) else {
            return false;
        };
        if &*el.name.local == "use" {
            let Some(name) = el
                .attr("href")
                .or_else(|| el.attr_ns(&ns!(xlink), "href"))
                .and_then(|s| s.strip_prefix('#'))
            else {
                return false;
            };
            let Some(target) = dom
                .descendants(root)
                .find(|&node| dom.attr(node, "id") == Some(name))
                .and_then(|n| dom.element(n))
            else {
                return false;
            };
            x -= el
                .attr("x")
                .and_then(|v| length(v, viewport.width, 16.))
                .unwrap_or(0.);
            y -= el
                .attr("y")
                .and_then(|v| length(v, viewport.height, 16.))
                .unwrap_or(0.);
            let Some(p) = local_clip_point(target, x, y) else {
                return false;
            };
            (x, y) = p;
            el = target;
        }
        if el.attr("display") == Some("none") || el.attr("visibility") == Some("hidden") {
            return false;
        }
        if &*el.name.local == "text" {
            let p = kurbo::Point::new(f64::from(x), f64::from(y));
            return glyphs
                .get(&id)
                .is_some_and(|paths| paths.iter().any(|g| g.winding(p) != 0));
        }
        let Some(bounds) = geometry(
            el,
            viewport,
            16.,
            super::Viewport {
                width: viewport.width,
                height: viewport.height,
            },
        ) else {
            return false;
        };
        if !bounds.contains(x, y) {
            return false;
        }
        let contains = |path: &BezPath| {
            let winding = path.winding(kurbo::Point::new(x as f64, y as f64));
            if el.attr("clip-rule") == Some("evenodd") {
                winding % 2 != 0
            } else {
                winding != 0
            }
        };
        match &*el.name.local {
            "rect" => true,
            "ellipse" | "circle" => {
                ((x - bounds.x) / bounds.width - 0.5).hypot((y - bounds.y) / bounds.height - 0.5)
                    <= 0.5
            }
            "path" => el
                .attr("d")
                .and_then(|v| BezPath::from_svg(v).ok())
                .is_some_and(|path| contains(&path)),
            "polygon" | "polyline" => {
                let mut p = BezPath::new();
                for (i, point) in
                    svgtypes::PointsParser::from(el.attr("points").unwrap_or_default()).enumerate()
                {
                    if i == 0 {
                        p.move_to(point)
                    } else {
                        p.line_to(point)
                    }
                }
                p.close_path();
                contains(&p)
            }
            _ => false,
        }
    })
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
    /// SVG graphics without CSS boxes take their viewport and scrolling
    /// ancestry from the replaced root which owns the graphics scene.
    pub fn svg_owner(&self, id: NodeId) -> Option<super::BoxId> {
        self.graphics.get(&id).map(|item| item.owner)
    }

    /// Bounds of the CSS clip for rectangular intersection calculations.
    /// A negative extent here is an empty clip, not an edge intersection.
    pub fn intersection_clip(&self, id: super::BoxId) -> Option<Rect> {
        let clip = &self.get(id).style.get_svg().clip_path;
        let area = |b: &ShapeGeometryBox| match b {
            ShapeGeometryBox::ShapeBox(ShapeBox::ContentBox) | ShapeGeometryBox::FillBox => {
                self.content_box(id)
            }
            ShapeGeometryBox::ShapeBox(ShapeBox::PaddingBox) => self.padding_box(id),
            ShapeGeometryBox::ShapeBox(ShapeBox::MarginBox) => self.margin_box(id),
            _ => self.border_box(id),
        };
        match clip {
            ClipPath::Box(b) => Some(area(b)),
            ClipPath::Shape(shape, b) => {
                let r = area(b);
                let BasicShape::Rect(inset) = &**shape else {
                    return None;
                };
                let w = Length::new(r.width);
                let h = Length::new(r.height);
                let l = inset.rect.3.resolve(w).px();
                let t = inset.rect.0.resolve(h).px();
                let right = inset.rect.1.resolve(w).px();
                let bottom = inset.rect.2.resolve(h).px();
                Some(Rect::new(
                    r.x + l,
                    r.y + t,
                    r.width - l - right,
                    r.height - t - bottom,
                ))
            }
            _ => None,
        }
    }

    /// A nested SVG inside foreignObject establishes a CSS viewport in
    /// the parent's local coordinates. Its viewBox can have another size.
    pub fn svg_resize_bounds(&self, dom: &Dom, id: NodeId) -> Option<Rect> {
        if let Some(el) = dom.element(id)
            && &*el.name.local == "svg"
            && let Some(parent) = dom.parent(id)
            && dom
                .local_name(parent)
                .is_some_and(|tag| &**tag == "foreignObject")
            && let Some(group) = self.graphics.get(&parent)
        {
            return geometry(el, group.bounds, 16., self.viewport);
        }
        self.svg_bounds(id, false)
    }

    /// IntersectionObserver includes the painted stroke in the target's
    /// extent. getBoundingClientRect continues to use the geometry box.
    pub fn svg_intersection_bounds(&self, id: NodeId) -> Option<Rect> {
        let item = self.graphics.get(&id)?;
        let origin = self.content_box(item.owner);
        let bounds = map_rect(item.transform, item.stroke_box).translate(origin.x, origin.y);
        self.fragment_rects(item.owner, bounds, false)
            .into_iter()
            .reduce(|a, b| a.union(&b))
    }

    pub fn svg_intersection_clips(&self, dom: &Dom, id: NodeId) -> Vec<Rect> {
        let transform = |el: &ElementData| {
            el.attr("transform")
                .and_then(|s| s.parse::<svgtypes::Transform>().ok())
                .map(|t| {
                    Matrix::new(
                        t.a as f32, t.b as f32, t.c as f32, t.d as f32, t.e as f32, t.f as f32,
                    )
                })
                .unwrap_or_else(Matrix::identity)
        };
        let mut clips = Vec::new();
        for n in std::iter::once(id).chain(dom.ancestors(id)) {
            let Some(graphic) = self.graphics.get(&n) else {
                break;
            };
            let Some(clip) = graphic.clip else { continue };
            let Some(el) = dom.element(clip) else {
                continue;
            };
            let object = el.attr("clipPathUnits") == Some("objectBoundingBox");
            let view = if object {
                Rect::new(0., 0., 1., 1.)
            } else {
                graphic.viewport
            };
            let mut local = transform(el);
            if object {
                let b = graphic.bounds;
                local = local.then(&Matrix::new(b.width, 0., 0., b.height, b.x, b.y));
            }
            let global = local.then(&graphic.transform);
            let bounds = dom
                .child_elements(clip)
                .filter_map(|child| {
                    let shape = dom.element(child)?;
                    let bounds = geometry(shape, view, 16., self.viewport)?;
                    Some(map_rect(transform(shape).then(&global), bounds))
                })
                .reduce(|a, b| a.union(&b));
            if let Some(bounds) = bounds {
                let origin = self.content_box(graphic.owner);
                clips.push(bounds.translate(origin.x, origin.y));
            }
        }
        clips
    }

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
            let point = euclid::point2(x - rect.x, y - rect.y);
            let p = inverse.transform_point(point);
            let (x, y) = (p.x, p.y);
            let Some(e) = dom.element(id) else { continue };
            let r = g.bounds;
            let tag = &*e.name.local;
            let half = g.hit_stroke * 0.5;
            // SVG boundaries belong to the shape, including the inside
            // edge of a stroke. CSS box containment is half-open.
            let inside = |pad: f32| {
                x >= r.x - pad && x <= r.right() + pad && y >= r.y - pad && y <= r.bottom() + pad
            };
            if !inside(half) {
                continue;
            }
            let hit = match tag {
                _ if g.hit_bbox => inside(0.),
                "text" | "tspan" | "textPath" => {
                    g.hit_fill && g.text.iter().any(|c| c.rect.contains(x, y))
                }
                "circle" | "ellipse" => {
                    use kurbo::ParamCurveNearest;
                    let (rx, ry) = (r.width * 0.5, r.height * 0.5);
                    let (dx, dy) = (x - r.x - rx, y - r.y - ry);
                    if rx <= 0. || ry <= 0. {
                        false
                    } else if g.hit_fill && (dx / rx).hypot(dy / ry) <= 1. {
                        true
                    } else if half <= 0. {
                        false
                    } else if rx == ry {
                        (dx.hypot(dy) - rx).abs() <= half
                    } else {
                        // A constant-width stroke is an offset curve, not
                        // another ellipse with both radii increased.
                        let ellipse = kurbo::Ellipse::new((0., 0.), (rx as f64, ry as f64), 0.);
                        let p = kurbo::Point::new(dx as f64, dy as f64);
                        ellipse.path_segments(0.001).any(|segment| {
                            segment.nearest(p, 0.001).distance_sq <= (half as f64 + 0.001).powi(2)
                        })
                    }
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
                    half > 0. && (x - ax - t * dx).hypot(y - ay - t * dy) <= half
                }
                "path" => e
                    .attr("d")
                    .and_then(|v| BezPath::from_svg(v).ok())
                    .is_some_and(|path| {
                        use kurbo::ParamCurveNearest;
                        let p = kurbo::Point::new(x as f64, y as f64);
                        (g.hit_fill && path.winding(p) != 0)
                            || (g.hit_stroke > 0.
                                && path.segments().any(|segment| {
                                    segment.nearest(p, 0.05).distance_sq
                                        <= (0.5 * f64::from(g.hit_stroke)).powi(2)
                                }))
                    }),
                "rect" => {
                    r.width > 0.
                        && r.height > 0.
                        && ((g.hit_fill && inside(0.))
                            || (half > 0.
                                && (x <= r.x + half
                                    || y <= r.y + half
                                    || x >= r.right() - half
                                    || y >= r.bottom() - half)))
                }
                _ => inside(0.),
            };
            if hit
                && std::iter::once(id)
                    .chain(dom.ancestors(id).take_while(|&n| n != root))
                    .all(|n| {
                        self.graphics.get(&n).is_none_or(|shape| {
                            if shape.clip.is_none() && shape.clip_style.is_none() {
                                return true;
                            }
                            let Some(inv) = shape.transform.inverse() else {
                                return false;
                            };
                            let local = inv.transform_point(point);
                            if let Some(clip) = shape.clip {
                                return clip_contains(
                                    dom,
                                    root,
                                    clip,
                                    (shape.bounds, shape.viewport),
                                    &self.clip_text,
                                    (local.x, local.y),
                                    0,
                                );
                            }
                            shape.clip_style.as_ref().is_none_or(|clip| {
                                css_clip_contains(
                                    clip,
                                    |b| match b {
                                        ShapeGeometryBox::FillBox
                                        | ShapeGeometryBox::ShapeBox(ShapeBox::ContentBox) => {
                                            shape.bounds
                                        }
                                        ShapeGeometryBox::ViewBox => shape.viewport,
                                        _ => shape.stroke_box,
                                    },
                                    local.x,
                                    local.y,
                                )
                            })
                        })
                    })
            {
                hits.push(id);
            }
        }
        hits.reverse();
        hits
    }

    fn text_clip_outlines(
        &self,
        dom: &Dom,
        styles: &StyleEngine,
        text: NodeId,
        view: Rect,
    ) -> Vec<BezPath> {
        use catpaw_text::{
            parley::PositionedLayoutItem,
            skrifa::{self, MetadataProvider},
        };
        let mut paths = Vec::new();
        let mut pen_x = 0.;
        let mut pen_y = 0.;
        let mut indices = std::collections::HashMap::<NodeId, usize>::new();
        for child in dom.descendants(text) {
            let Some(raw) = dom.node(child).as_text().filter(|v| !v.trim().is_empty()) else {
                continue;
            };
            let Some(owner) = dom.parent_element(child) else {
                continue;
            };
            let Some(style) = styles.primary_style(owner) else {
                continue;
            };
            if style.clone_display().is_none()
                || style.get_inherited_box().visibility
                    != style::computed_values::visibility::T::Visible
            {
                continue;
            }
            let size = style.clone_font_size().used_size().px();
            let values = |e: NodeId, axis: &str, basis: f32| {
                dom.attr(e, axis)
                    .unwrap_or_default()
                    .split(|c: char| c.is_ascii_whitespace() || c == ',')
                    .filter_map(|v| length(v, basis, size))
                    .collect::<Vec<_>>()
            };
            let mut owners = Vec::new();
            for e in dom.ancestors(child) {
                owners.push((e, values(e, "x", view.width), values(e, "y", view.height)));
                if e == text {
                    break;
                }
            }
            let layout = self.control_text(&style, raw, None);
            for line in layout.lines() {
                for item in line.items() {
                    let PositionedLayoutItem::GlyphRun(run) = item else {
                        continue;
                    };
                    let font = run.run().font();
                    let Ok(face) = skrifa::FontRef::from_index(font.data.as_ref(), font.index)
                    else {
                        continue;
                    };
                    let coords = run
                        .run()
                        .normalized_coords()
                        .iter()
                        .map(|c| skrifa::instance::NormalizedCoord::from_bits(*c))
                        .collect::<Vec<_>>();
                    for cluster in run.run().visual_clusters() {
                        // Nested tspans override only the coordinates they supply.
                        for (e, xs, ys) in owners.iter().rev() {
                            let i = indices.entry(*e).or_default();
                            if let Some(&x) = xs.get(*i) {
                                pen_x = x;
                            }
                            if let Some(&y) = ys.get(*i) {
                                pen_y = y;
                            }
                            *i += 1;
                        }
                        let mut advance = 0.;
                        for glyph in cluster.glyphs() {
                            let mut pen = ClipPen {
                                path: BezPath::new(),
                                x: pen_x + advance + glyph.x,
                                y: pen_y + glyph.y,
                            };
                            advance += glyph.advance;
                            let Some(outline) =
                                face.outline_glyphs().get(skrifa::GlyphId::new(glyph.id))
                            else {
                                continue;
                            };
                            let settings = skrifa::outline::DrawSettings::unhinted(
                                skrifa::instance::Size::new(run.run().font_size()),
                                skrifa::instance::LocationRef::new(&coords),
                            );
                            if outline.draw(settings, &mut pen).is_ok() && !pen.path.is_empty() {
                                paths.push(pen.path);
                            }
                        }
                        pen_x += cluster.advance();
                    }
                }
            }
        }
        paths
    }

    pub(crate) fn collect_graphics(&mut self, dom: &Dom, styles: &StyleEngine) {
        if self.resolve_replaced_sizes(dom, styles) {
            self.collect_frame(dom, styles, &SvgFrame::default());
        }
    }

    // Resolve ratio-only SVGs against the measured containing block.
    // Percentage attributes are CSS sizes, never intrinsic pixel lengths.
    // Remeasure affected paths before collecting geometry for paint/hits.
    // Report whether any inline SVG needs graphics collection so that
    // ordinary documents still need only one scan of their layout boxes.
    fn resolve_replaced_sizes(&mut self, dom: &Dom, styles: &StyleEngine) -> bool {
        let mut inline_svg = false;
        let sizes = ImageSizes::for_document(dom);
        let images = sizes.as_ref().map(|s| s.entries.borrow());
        let mut changes = Vec::new();
        for (id, b) in &self.boxes {
            if b.kind != super::BoxKind::Replaced {
                continue;
            }
            let Some(node) = b.node else { continue };
            let Some(el) = dom.element(node) else {
                continue;
            };
            let mut size = if let Some(size) = images.as_ref().and_then(|m| m.get(&node)) {
                *size
            } else if el.name.ns == ns!(svg) && &*el.name.local == "svg" {
                inline_svg = true;
                let dimension = |name| {
                    let attr = el.attr(name)?;
                    if attr.trim().ends_with('%') {
                        return None;
                    }
                    length(attr, 0., b.style.clone_font_size().used_size().px())
                        .filter(|&n| n >= 0.)
                };
                let width = dimension("width");
                let height = dimension("height");
                let ratio = width
                    .zip(height)
                    .filter(|&(w, h)| w > 0. && h > 0.)
                    .map(|(w, h)| w / h)
                    .or_else(|| {
                        let v = el.attr("viewBox")?.parse::<ViewBox>().ok()?;
                        (v.w > 0. && v.h > 0.).then_some((v.w / v.h) as f32)
                    });
                super::Intrinsic {
                    width,
                    height,
                    ratio,
                    default_width: 300.,
                    default_height: 150.,
                }
            } else if el.is_html()
                && matches!(&*el.name.local, "iframe" | "frame")
                && ["width", "height"]
                    .iter()
                    .any(|name| el.attr(name).is_some_and(|v| v.contains('%')))
            {
                super::Intrinsic {
                    default_width: 300.,
                    default_height: 150.,
                    ..Default::default()
                }
            } else {
                continue;
            };
            if let Some(ratio) = size.ratio
                && size.width.is_none()
                && size.height.is_none()
                && let Some(parent) = b.parent
            {
                let width = self.content_box(parent).width;
                if width > 0. && ratio > 0. {
                    size.default_width = width;
                    size.default_height = width / ratio;
                }
            }
            if b.intrinsic != size {
                changes.push((id, size));
            }
        }
        // Fragmented and vertical trees have already been converted to
        // physical fragments. Those boxes cannot be relaid out in place.
        if changes.is_empty()
            || !self.column_fragments.is_empty()
            || self
                .boxes
                .values()
                .any(|b| b.style.writing_mode.is_vertical())
        {
            return inline_svg;
        }
        for (id, size) in changes {
            self.boxes[id].intrinsic = size;
            let mut next = Some(id);
            while let Some(key) = next {
                let b = &mut self.boxes[key];
                b.cache.clear();
                if let Some(context) = &mut b.inline {
                    context.line_inputs = None;
                }
                next = b.parent;
            }
        }
        super::tree::perform_layout(self);
        super::tree::layout_root_oof(self);
        query::place(self);
        self.position_auto_insets(dom);
        query::place(self);
        if self
            .boxes
            .values()
            .any(super::anchor_position::has_references)
        {
            self.resolve_position_anchors(dom, styles);
        }
        inline_svg
    }

    pub fn apply_svg_frame(&mut self, dom: &Dom, styles: &StyleEngine, frame: &SvgFrame) {
        if self.svg_generation == frame.generation || (self.svg_generation == 0 && frame.is_empty())
        {
            return;
        }
        self.graphics.clear();
        self.clip_text.clear();
        self.collect_frame(dom, styles, frame);
        self.svg_generation = if frame.is_empty() {
            0
        } else {
            frame.generation
        };
    }

    fn collect_frame(&mut self, dom: &Dom, styles: &StyleEngine, frame: &SvgFrame) {
        use style::values::specified::ui::PointerEvents;
        for (owner, b) in &self.boxes {
            if b.kind != super::BoxKind::Replaced {
                continue;
            }
            let Some(root) = b.node else { continue };
            let Some(element) = frame.element(dom, root) else {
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
                    hit_fill: false,
                    hit_stroke: 0.,
                    hit_bbox: false,
                    pointer: false,
                    group: true,
                    text: Vec::new(),
                    clip: None,
                    clip_style: None,
                    stroke_box: Rect::default(),
                },
            );
            let mut nodes = Vec::new();
            let mut ids = std::collections::HashMap::new();
            for id in dom.descendants(root) {
                if let Some(name) = dom.attr(id, "id") {
                    ids.entry(name).or_insert(id);
                }
            }
            for id in dom.descendants(root) {
                let Some(el) = frame.element(dom, id) else {
                    continue;
                };
                let name = &*el.name.local;
                if name == "text"
                    && dom
                        .parent_element(id)
                        .and_then(|p| dom.local_name(p))
                        .is_some_and(|n| &**n == "clipPath")
                {
                    let paths = self.text_clip_outlines(dom, styles, id, view);
                    self.clip_text.insert(id, paths);
                    continue;
                }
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
                if frame.value(id, "display") == Some("none")
                    || (frame.value(id, "display").is_none() && style.clone_display().is_none())
                {
                    continue;
                }
                let mut view = group.viewport;
                let mut transform = group.transform;
                let em = style.clone_font_size().used_size().px();
                let local = frame
                    .value(id, "transform")
                    .and_then(|s| s.parse::<svgtypes::Transform>().ok())
                    .map(|m| {
                        Matrix::new(
                            m.a as f32, m.b as f32, m.c as f32, m.d as f32, m.e as f32, m.f as f32,
                        )
                    })
                    .or_else(|| local_transform(dom, id, view, &style, self.viewport))
                    .unwrap_or_else(Matrix::identity);
                transform = local.then(&transform);
                let mut box_bounds = geometry(el, view, em, self.viewport);
                if matches!(name, "rect" | "image" | "foreignObject")
                    && let Some(bounds) = &mut box_bounds
                {
                    if frame.value(id, "width").is_none()
                        && let Size::LengthPercentage(v) = style.clone_width()
                    {
                        bounds.width = v.0.resolve(Length::new(view.width)).px();
                    }
                    if frame.value(id, "height").is_none()
                        && let Size::LengthPercentage(v) = style.clone_height()
                    {
                        bounds.height = v.0.resolve(Length::new(view.height)).px();
                    }
                }
                let mut group_box = false;
                let mut text = Vec::new();
                let pointer = style.get_inherited_ui().pointer_events;
                let visible = style.get_inherited_box().visibility
                    == style::computed_values::visibility::T::Visible;
                let mut enabled = match pointer {
                    PointerEvents::None => false,
                    PointerEvents::Auto
                    | PointerEvents::Visiblepainted
                    | PointerEvents::Visiblefill
                    | PointerEvents::Visiblestroke
                    | PointerEvents::Visible => visible,
                    _ => true,
                };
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
                        if name == "tspan" && !group.text.is_empty() {
                            if el.attr("x").is_none() {
                                x = group.bounds.right();
                            }
                            x += el
                                .attr("dx")
                                .and_then(|v| length(v, view.width, em))
                                .unwrap_or(0.);
                            y += el
                                .attr("dy")
                                .and_then(|v| length(v, view.height, em))
                                .unwrap_or(0.);
                        }
                        if name == "textPath" {
                            if let Some(link) = el
                                .attr("href")
                                .or_else(|| el.attr_ns(&ns!(xlink), "href"))
                                .and_then(|s| s.strip_prefix('#'))
                                && let Some(path) = dom
                                    .descendants(root)
                                    .find(|&p| dom.attr(p, "id") == Some(link))
                                && let Some(bounds) =
                                    geometry(dom.element(path).unwrap(), view, em, self.viewport)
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
                // Paint presence is independent of alpha. The geometric
                // stroke can receive events even if it is not painted.
                let painted_stroke = !matches!(style.clone_stroke().kind, SVGPaintKind::None);
                let width = stroke_width(&style, view);
                let stroke = if painted_stroke { width } else { 0. };
                let (hit_fill, hit_stroke) = match pointer {
                    PointerEvents::Auto
                    | PointerEvents::Painted
                    | PointerEvents::Visiblepainted => (
                        !matches!(style.clone_fill().kind, SVGPaintKind::None),
                        painted_stroke,
                    ),
                    PointerEvents::Stroke | PointerEvents::Visiblestroke => (false, true),
                    PointerEvents::Fill | PointerEvents::Visiblefill => (true, false),
                    PointerEvents::Visible | PointerEvents::All => (true, true),
                    _ => (false, false),
                };
                let clip = clip_fragment(dom, &style)
                    .and_then(|name| ids.get(name.as_str()).copied())
                    .filter(|&target| {
                        dom.local_name(target)
                            .is_some_and(|tag| &**tag == "clipPath")
                    });
                let clip_style = match &style.get_svg().clip_path {
                    ClipPath::None | ClipPath::Url(_) => None,
                    other => Some(Box::new(other.clone())),
                };
                let bounds = box_bounds.unwrap_or_default();
                let stroke_box = Rect::new(
                    bounds.x - stroke * 0.5,
                    bounds.y - stroke * 0.5,
                    bounds.width + stroke,
                    bounds.height + stroke,
                );
                nodes.push((id, parent));
                self.graphics.insert(
                    id,
                    Graphic {
                        owner,
                        bounds,
                        transform,
                        viewport: view,
                        stroke,
                        hit_bbox: pointer == PointerEvents::BoundingBox,
                        hit_fill: hit_fill || (!text.is_empty() && hit_stroke),
                        hit_stroke: if hit_stroke { width } else { 0. },
                        pointer: enabled,
                        group: group_box,
                        text,
                        clip,
                        clip_style,
                        stroke_box,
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
                    if p.text.is_empty() {
                        continue;
                    }
                    populated.insert(parent);
                }
                let Some(inverse) = p.transform.inverse() else {
                    continue;
                };
                let bounds = map_rect(node.transform.then(&inverse), node.bounds);
                let stroke_box = map_rect(node.transform.then(&inverse), node.stroke_box);
                if let Some(parent_box) = self.graphics.get_mut(&parent) {
                    parent_box.stroke_box = if populated.contains(&parent) {
                        parent_box.stroke_box.union(&stroke_box)
                    } else {
                        stroke_box
                    };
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
