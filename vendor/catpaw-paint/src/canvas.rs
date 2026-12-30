//! A Canvas 2D raster backend over tiny-skia: the state, paths, text and
//! pixels behind `CanvasRenderingContext2D`. The Web API layer maps calls
//! onto this; nothing here knows about the DOM.

pub use style::color::ColorSpace;
mod composite;
mod float;
pub(crate) use composite::{blur_line, colorize};
pub use float::FloatImage;
use float::Samples;
mod gradients;
use std::sync::{Arc, Mutex};

use catpaw_text::parley::style::{
    FontFamily, FontFamilyName, FontStyle, FontWeight, GenericFamily, StyleProperty,
};
use catpaw_text::parley::{self, Alignment, AlignmentOptions, PositionedLayoutItem};
use catpaw_text::{Brush, Fonts, shared_fonts, skrifa};
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Shader, SpreadMode, Stroke,
    StrokeDash, Transform,
};

/// Parses a CSS color as canvas styles take them; `None` for what is not
/// a color.
pub fn parse_color(css: &str) -> Option<Color> {
    let [r, g, b, a] = crate::Rgba::from_style(&catpaw_style::supports::canvas_color(css)?).0;
    Color::from_rgba(
        r.clamp(0., 1.),
        g.clamp(0., 1.),
        b.clamp(0., 1.),
        a.clamp(0., 1.),
    )
}

/// Keep the normalized CSS representation for a modern color, alongside
/// the sRGB raster value. Hex serialization is only for legacy syntax.
pub fn drawing_color(css: &str, base: Option<&str>, dark: bool) -> Option<(Color, Option<String>)> {
    drawing_color_in(css, base, dark, ColorSpace::Srgb).map(|(color, text, _)| (color, text))
}

pub fn drawing_color_in(
    css: &str,
    base: Option<&str>,
    dark: bool,
    space: ColorSpace,
) -> Option<(Color, Option<String>, [f32; 4])> {
    use style_traits::ToCss;
    let absolute = catpaw_style::supports::canvas_color_with_base(css, base, dark)?;
    let text = if !absolute.is_legacy_syntax() {
        Some(absolute.to_css_string())
    } else if space != ColorSpace::Srgb {
        let [r, g, b, a] = crate::Rgba::from_style(&absolute)
            .0
            .map(|v| v.clamp(0., 1.));
        Some(serialize_color(Color::from_rgba(r, g, b, a)?))
    } else {
        None
    };
    let [r, g, b, a] = *absolute.to_color_space(space).raw_components();
    Some((
        Color::from_rgba(
            r.clamp(0., 1.),
            g.clamp(0., 1.),
            b.clamp(0., 1.),
            a.clamp(0., 1.),
        )?,
        text,
        [r, g, b, a],
    ))
}

/// Convert unpremultiplied channels. Keep out-of-range components until
/// the destination format is known, since floating-point ImageData can
/// represent colors outside the destination gamut.
pub fn convert_rgb(rgb: [f32; 3], from: ColorSpace, to: ColorSpace) -> [f32; 3] {
    if from == to {
        return rgb;
    }
    let color =
        style::color::AbsoluteColor::new(from, rgb[0], rgb[1], rgb[2], 1.).to_color_space(to);
    let [r, g, b, _] = *color.raw_components();
    [r, g, b]
}

/// tiny-skia stores premultiplied channels. Convert in straight color
/// space and restore the original alpha before returning to the renderer.
pub fn convert_pixmap(image: &mut Pixmap, from: ColorSpace, to: ColorSpace) {
    if from == to {
        return;
    }
    for pixel in image.data_mut().chunks_exact_mut(4) {
        let a = f32::from(pixel[3]);
        if a == 0. {
            continue;
        }
        let rgb = std::array::from_fn(|i| f32::from(pixel[i]) / a);
        let converted = convert_rgb(rgb, from, to).map(|v| (v.clamp(0., 1.) * a).round() as u8);
        pixel[..3].copy_from_slice(&converted);
    }
}

/// A color as `fillStyle` reports it: `#rrggbb`, or `rgba(r, g, b, a)`
/// when not opaque.
pub fn serialize_color(color: Color) -> String {
    let c = color.to_color_u8();
    if c.alpha() == 255 {
        format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
    } else {
        let mut alpha = f32::from(c.alpha()) / 255.;
        for factor in [10., 100., 1000.] {
            let rounded = (alpha * factor).round() / factor;
            if (rounded * 255.).round() as u8 == c.alpha() {
                alpha = rounded;
                break;
            }
        }
        format!("rgba({}, {}, {}, {})", c.red(), c.green(), c.blue(), alpha)
    }
}

/// A fill or stroke style.
#[derive(Clone, Debug)]
pub enum Style {
    Color(Color),
    /// A snapshot of the source with the pattern object's live transform.
    Pattern {
        image: Arc<Pixmap>,
        precise: Option<Arc<FloatImage>>,
        matrix: std::rc::Rc<std::cell::Cell<Transform>>,
        repeat_x: bool,
        repeat_y: bool,
    },
    Linear {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: Vec<(f32, Color)>,
    },
    Radial {
        x0: f32,
        y0: f32,
        r0: f32,
        x1: f32,
        y1: f32,
        r1: f32,
        stops: Vec<(f32, Color)>,
    },
    Conic {
        angle: f32,
        x: f32,
        y: f32,
        stops: Vec<(f32, Color)>,
    },
}

impl Style {
    /// Raster gradients use linear interpolation between stops. Sample
    /// a bounded number of intermediate colors in premultiplied Oklab
    /// for a gradient which contains non-legacy CSS colors.
    pub fn oklab_gradient(mut self) -> Self {
        use style::color::{AbsoluteColor, ColorSpace};
        let stops = match &mut self {
            Self::Linear { stops, .. } | Self::Radial { stops, .. } | Self::Conic { stops, .. } => {
                stops
            }
            _ => return self,
        };
        if stops.len() < 2 {
            return self;
        }
        let steps = (4096 / stops.len()).clamp(1, 32);
        if steps < 2 {
            return self;
        }
        let lab = |color: Color| {
            let v = AbsoluteColor::new(
                ColorSpace::Srgb,
                color.red(),
                color.green(),
                color.blue(),
                color.alpha(),
            )
            .to_color_space(ColorSpace::Oklab);
            *v.raw_components()
        };
        let mut expanded = Vec::new();
        for interval in stops.windows(2) {
            let (a, b) = (interval[0], interval[1]);
            expanded.push(a);
            if a.0 >= b.0 {
                continue;
            }
            let left = lab(a.1);
            let right = lab(b.1);
            for i in 1..steps {
                let t = i as f32 / steps as f32;
                let alpha = left[3] * (1. - t) + right[3] * t;
                let blend = |k: usize| {
                    if alpha == 0. {
                        0.
                    } else {
                        (left[k] * left[3] * (1. - t) + right[k] * right[3] * t) / alpha
                    }
                };
                let color =
                    AbsoluteColor::new(ColorSpace::Oklab, blend(0), blend(1), blend(2), alpha);
                let [r, g, b1, a1] = crate::Rgba::from_style(&color).0;
                if let Some(color) = Color::from_rgba(
                    r.clamp(0., 1.),
                    g.clamp(0., 1.),
                    b1.clamp(0., 1.),
                    a1.clamp(0., 1.),
                ) {
                    expanded.push((a.0 + (b.0 - a.0) * t, color));
                }
            }
        }
        expanded.push(*stops.last().unwrap());
        *stops = expanded;
        self
    }

    fn transparent(&self) -> bool {
        match self {
            Self::Color(color) => color.alpha() == 0.,
            Self::Linear {
                x0,
                y0,
                x1,
                y1,
                stops,
            } => stops.is_empty() || (x0 == x1 && y0 == y1),
            Self::Radial {
                x0,
                y0,
                x1,
                y1,
                r0,
                r1,
                stops,
            } => stops.is_empty() || (x0 == x1 && y0 == y1 && r0 == r1),
            Self::Conic { stops, .. } => stops.is_empty(),
            Self::Pattern { .. } => false,
        }
    }
}

/// The font a context draws text with, from the `font` shorthand.
#[derive(Clone, Debug)]
pub struct Font {
    pub families: Vec<FontFamilyName<'static>>,
    pub size: f32,
    pub weight: f32,
    pub italic: bool,
    pub small_caps: bool,
    /// The shorthand as `font` reports it.
    pub css: String,
}

impl Default for Font {
    fn default() -> Self {
        Self {
            families: vec![FontFamilyName::Generic(GenericFamily::SansSerif)],
            size: 10.0,
            weight: 400.0,
            italic: false,
            small_caps: false,
            css: "10px sans-serif".to_string(),
        }
    }
}

impl Font {
    /// Reads `[style] [variant] [weight] size[/line-height] family, ...`;
    /// `None` when the shorthand is not understood (the context keeps its
    /// font then).
    pub fn parse(css: &str, base: f32) -> Option<Self> {
        let mut italic = false;
        let mut small_caps = false;
        let mut weight = 400.0f32;
        let mut size = None;
        let mut rest = String::new();
        let mut tokens = css.split_whitespace();
        for token in tokens.by_ref() {
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "normal" => {}
                "small-caps" => small_caps = true,
                "italic" | "oblique" => italic = true,
                "bold" | "bolder" => weight = 700.0,
                "lighter" => weight = 300.0,
                _ if lower.chars().all(|c| c.is_ascii_digit()) && lower.len() == 3 => {
                    weight = lower.parse().ok()?;
                }
                _ => {
                    let size_part = lower.split('/').next().unwrap_or(&lower);
                    size = Some(parse_length(size_part, base)?);
                    break;
                }
            }
        }
        let size = size?;
        for token in tokens {
            if !rest.is_empty() {
                rest.push(' ');
            }
            rest.push_str(token);
        }
        if rest.is_empty() {
            return None;
        }
        let families: Vec<FontFamilyName<'static>> = rest
            .split(',')
            .map(|f| f.trim().trim_matches(|c| c == '"' || c == '\''))
            .filter(|f| !f.is_empty())
            .map(|f| match f.to_ascii_lowercase().as_str() {
                "sans-serif" => FontFamilyName::Generic(GenericFamily::SansSerif),
                "serif" => FontFamilyName::Generic(GenericFamily::Serif),
                "monospace" => FontFamilyName::Generic(GenericFamily::Monospace),
                "cursive" => FontFamilyName::Generic(GenericFamily::Cursive),
                "fantasy" => FontFamilyName::Generic(GenericFamily::Fantasy),
                "system-ui" | "-apple-system" | "blinkmacsystemfont" => {
                    FontFamilyName::Generic(GenericFamily::SystemUi)
                }
                _ => FontFamilyName::Named(std::borrow::Cow::Owned(f.to_string())),
            })
            .collect();
        if families.is_empty() {
            return None;
        }
        let mut canonical = String::new();
        if italic {
            canonical.push_str("italic ");
        }
        if small_caps {
            canonical.push_str("small-caps ");
        }
        if weight != 400.0 {
            if weight == 700.0 {
                canonical.push_str("bold ");
            } else {
                canonical.push_str(&format!("{weight} "));
            }
        }
        canonical.push_str(&format!("{}px ", trim_float(size)));
        let names: Vec<String> = families
            .iter()
            .map(|f| match f {
                FontFamilyName::Named(n) => {
                    if n.contains(' ') {
                        format!("\"{n}\"")
                    } else {
                        n.to_string()
                    }
                }
                FontFamilyName::Generic(g) => match g {
                    GenericFamily::SansSerif => "sans-serif",
                    GenericFamily::Serif => "serif",
                    GenericFamily::Monospace => "monospace",
                    GenericFamily::Cursive => "cursive",
                    GenericFamily::Fantasy => "fantasy",
                    _ => "system-ui",
                }
                .to_string(),
            })
            .collect();
        canonical.push_str(&names.join(", "));
        Some(Self {
            families,
            size,
            weight,
            italic,
            small_caps,
            css: canonical,
        })
    }
}

fn trim_float(v: f32) -> String {
    let s = format!("{v}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn parse_length(s: &str, base: f32) -> Option<f32> {
    let (number, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic() || c == '%')?);
    let value: f32 = number.parse().ok()?;
    let px = match unit {
        "px" => value,
        "pt" => value * 4.0 / 3.0,
        "pc" => value * 16.0,
        "em" => value * base,
        "rem" => value * 16.,
        "%" => value / 100.0 * base,
        "in" => value * 96.0,
        "cm" => value * 96.0 / 2.54,
        "mm" => value * 96.0 / 25.4,
        _ => return None,
    };
    (px >= 0.0).then_some(px)
}

/// Keep relative lengths in specified units until the font is chosen for drawing.
#[derive(Clone, Debug)]
pub struct Spacing(f32, String);

impl Default for Spacing {
    fn default() -> Self {
        Self(0.0, "px".into())
    }
}

impl Spacing {
    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim();
        let n = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let unit = s[n.len()..].to_ascii_lowercase();
        if n.ends_with('.')
            || !matches!(
                unit.as_str(),
                "px" | "em" | "rem" | "ic" | "ch" | "ex" | "pt" | "pc" | "in" | "cm" | "mm" | "q"
            )
        {
            return None;
        }
        let number = n.parse::<f32>().ok()?;
        (number.is_finite() && number.abs() < f32::MAX / 100.).then_some(Self(number, unit))
    }

    pub fn css(&self) -> String {
        format!("{}{}", trim_float(self.0), self.1)
    }

    fn resolve(&self, font_size: f32) -> f32 {
        self.0
            * match self.1.as_str() {
                "em" | "ic" => font_size,
                "ch" | "ex" => font_size * 0.5,
                "pt" => 96. / 72.,
                "pc" | "rem" => 16.,
                "in" => 96.,
                "cm" => 96. / 2.54,
                "mm" => 96. / 25.4,
                "q" => 96. / 101.6,
                _ => 1.,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Start,
    End,
    Left,
    Right,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextBaseline {
    Top,
    Hanging,
    Middle,
    Alphabetic,
    Ideographic,
    Bottom,
}

/// The drawing state `save()` and `restore()` keep.
#[derive(Clone)]
pub struct State {
    pub transform: Transform,
    pub fill: Style,
    pub stroke: Style,
    pub float_fill: Option<[f32; 4]>,
    pub float_stroke: Option<[f32; 4]>,
    pub line_width: f32,
    pub line_cap: LineCap,
    pub line_join: LineJoin,
    pub miter_limit: f32,
    pub dash: Vec<f32>,
    pub dash_offset: f32,
    pub global_alpha: f32,
    pub blend: BlendMode,
    pub smooth_images: bool,
    pub shadow: (f32, f32, f32, Color),
    pub alpha: bool,
    pub filter: String,
    /// The composite operation as script set it.
    pub composite: String,
    pub clip: Option<Arc<Mask>>,
    pub font: Font,
    pub font_kerning: &'static str,
    pub font_stretch: &'static str,
    pub font_caps: &'static str,
    pub text_rendering: &'static str,
    pub text_align: TextAlign,
    pub text_baseline: TextBaseline,
    pub direction_rtl: bool,
    pub letter_spacing: Spacing,
    pub word_spacing: Spacing,
}

impl Default for State {
    fn default() -> Self {
        Self {
            transform: Transform::identity(),
            fill: Style::Color(Color::BLACK),
            stroke: Style::Color(Color::BLACK),
            float_fill: Some([0., 0., 0., 1.]),
            float_stroke: Some([0., 0., 0., 1.]),
            line_width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            miter_limit: 10.0,
            dash: Vec::new(),
            dash_offset: 0.0,
            global_alpha: 1.0,
            blend: BlendMode::SourceOver,
            smooth_images: true,
            shadow: (0., 0., 0., Color::TRANSPARENT),
            alpha: true,
            filter: "none".to_string(),
            composite: "source-over".to_string(),
            clip: None,
            font: Font::default(),
            font_kerning: "auto",
            font_stretch: "normal",
            font_caps: "normal",
            text_rendering: "auto",
            text_align: TextAlign::Start,
            text_baseline: TextBaseline::Alphabetic,
            direction_rtl: false,
            letter_spacing: Spacing::default(),
            word_spacing: Spacing::default(),
        }
    }
}

/// `globalCompositeOperation` names tiny-skia can blend.
pub fn blend_mode(name: &str) -> Option<BlendMode> {
    Some(match name {
        "source-over" => BlendMode::SourceOver,
        "source-in" => BlendMode::SourceIn,
        "source-out" => BlendMode::SourceOut,
        "source-atop" => BlendMode::SourceAtop,
        "destination-over" => BlendMode::DestinationOver,
        "destination-in" => BlendMode::DestinationIn,
        "destination-out" => BlendMode::DestinationOut,
        "destination-atop" => BlendMode::DestinationAtop,
        "lighter" => BlendMode::Plus,
        "copy" => BlendMode::Source,
        "clear" => BlendMode::Clear,
        "xor" => BlendMode::Xor,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        _ => return None,
    })
}

/// A path in user space, as `Path2D` and the context's current path.
#[derive(Clone, Default)]
pub struct Path2d {
    builder: PathBuilder,
    /// The subpath's first point, for `closePath` and `arcTo`.
    start: Option<(f32, f32)>,
    current: Option<(f32, f32)>,
}

impl Path2d {
    /// Parse SVG path data for Canvas Path2D and CSS path() clipping.
    pub fn from_svg(input: &str) -> Self {
        let f = |v: f64| v as f32;
        use svgtypes::{SimplePathSegment as Segment, SimplifyingPathParser};
        let mut path = Path2d::default();
        // The SVG parser normalizes relative, smooth and arc commands.
        // Retain the successfully parsed prefix on malformed input.
        for segment in SimplifyingPathParser::from(input).map_while(Result::ok) {
            match segment {
                Segment::MoveTo { x, y } => path.move_to(f(x), f(y)),
                Segment::LineTo { x, y } => path.line_to(f(x), f(y)),
                Segment::CurveTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => path.cubic_to(f(x1), f(y1), f(x2), f(y2), f(x), f(y)),
                Segment::Quadratic { x1, y1, x, y } => path.quad_to(f(x1), f(y1), f(x), f(y)),
                Segment::ClosePath => path.close(),
            }
        }
        path
    }
    pub fn is_empty(&self) -> bool {
        self.current.is_none()
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        self.builder.move_to(x, y);
        self.start = Some((x, y));
        self.current = Some((x, y));
    }

    fn ensure_start(&mut self, x: f32, y: f32) {
        if self.current.is_none() {
            self.move_to(x, y);
        }
    }

    pub fn line_to(&mut self, x: f32, y: f32) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        if self.current.is_none() {
            self.move_to(x, y);
            return;
        }
        self.builder.line_to(x, y);
        self.current = Some((x, y));
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        if ![cx, cy, x, y].iter().all(|v| v.is_finite()) {
            return;
        }
        self.ensure_start(cx, cy);
        self.builder.quad_to(cx, cy, x, y);
        self.current = Some((x, y));
    }

    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        if ![c1x, c1y, c2x, c2y, x, y].iter().all(|v| v.is_finite()) {
            return;
        }
        self.ensure_start(c1x, c1y);
        self.builder.cubic_to(c1x, c1y, c2x, c2y, x, y);
        self.current = Some((x, y));
    }

    pub fn close(&mut self) {
        if let Some(start) = self.start
            && self.current.is_some()
        {
            self.builder.close();
            self.builder.move_to(start.0, start.1);
            self.current = Some(start);
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if ![x, y, w, h].iter().all(|v| v.is_finite()) {
            return;
        }
        self.move_to(x, y);
        self.line_to(x + w, y);
        self.line_to(x + w, y + h);
        self.line_to(x, y + h);
        self.close();
    }

    /// Corner radii in order: top-left, top-right, bottom-right,
    /// bottom-left.
    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radii: [(f32, f32); 4]) {
        if ![x, y, w, h].iter().all(|n| n.is_finite())
            || !radii.iter().all(|(a, b)| a.is_finite() && b.is_finite())
        {
            return;
        }
        // All corners shrink by one factor when a pair would overlap.
        let [tl, tr, br, bl] = radii;
        let mut factor = 1.0f32;
        for (extent, used) in [
            (w, tl.0 + tr.0),
            (w, bl.0 + br.0),
            (h, tl.1 + bl.1),
            (h, tr.1 + br.1),
        ] {
            if used > 0. {
                factor = factor.min(extent.abs() / used);
            }
        }
        let [(ax, ay), (bx, by), (cx, cy), (dx, dy)] =
            radii.map(|(a, b)| (a * factor * w.signum(), b * factor * h.signum()));
        let right = x + w;
        let bottom = y + h;
        // Cubic approximation of each quarter ellipse. Preserve winding
        // for negative dimensions and the post-close current point.
        const K: f32 = 0.552_284_8;
        self.move_to(x + ax, y);
        self.line_to(right - bx, y);
        self.cubic_to(
            right - bx + K * bx,
            y,
            right,
            y + by - K * by,
            right,
            y + by,
        );
        self.line_to(right, bottom - cy);
        self.cubic_to(
            right,
            bottom - cy + K * cy,
            right - cx + K * cx,
            bottom,
            right - cx,
            bottom,
        );
        self.line_to(x + dx, bottom);
        self.cubic_to(
            x + dx - K * dx,
            bottom,
            x,
            bottom - dy + K * dy,
            x,
            bottom - dy,
        );
        self.line_to(x, y + ay);
        self.cubic_to(x, y + ay - K * ay, x + ax - K * ax, y, x + ax, y);
        self.close();
        self.move_to(x, y);
    }

    /// `arc()`: a circular arc, continuing the subpath from a line to
    /// its start.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&mut self, x: f32, y: f32, r: f32, a0: f32, a1: f32, ccw: bool) {
        self.ellipse(x, y, r, r, 0.0, a0, a1, ccw);
    }

    /// `ellipse()`.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(
        &mut self,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        rotation: f32,
        a0: f32,
        a1: f32,
        ccw: bool,
    ) {
        if ![x, y, rx, ry, rotation, a0, a1]
            .iter()
            .all(|v| v.is_finite())
            || rx < 0.0
            || ry < 0.0
        {
            return;
        }
        let tau = std::f32::consts::TAU;
        let mut sweep = a1 - a0;
        if ccw {
            if sweep <= -tau {
                sweep = -tau;
            } else {
                sweep = sweep.rem_euclid(tau);
                if sweep > 0.0 {
                    sweep -= tau;
                }
                if sweep == 0.0 && a1 != a0 {
                    sweep = -tau;
                }
            }
        } else if sweep >= tau {
            sweep = tau;
        } else {
            sweep = sweep.rem_euclid(tau);
            if sweep == 0.0 && a1 != a0 {
                sweep = tau;
            }
        }
        let (sin_r, cos_r) = rotation.sin_cos();
        let point = |a: f32| {
            let (px, py) = (rx * a.cos(), ry * a.sin());
            (x + px * cos_r - py * sin_r, y + px * sin_r + py * cos_r)
        };
        let (sx, sy) = point(a0);
        if self.current.is_none() {
            self.move_to(sx, sy);
        } else {
            self.line_to(sx, sy);
        }
        // Cubic segments of at most a quarter turn.
        let segments = ((sweep.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as usize).max(1);
        let step = sweep / segments as f32;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let mut a = a0;
        for _ in 0..segments {
            let b = a + step;
            let (cos_a, sin_a) = (a.cos(), a.sin());
            let (cos_b, sin_b) = (b.cos(), b.sin());
            // Control points on the unit circle, then scaled and rotated.
            let c1 = (cos_a - k * sin_a, sin_a + k * cos_a);
            let c2 = (cos_b + k * sin_b, sin_b - k * cos_b);
            let map = |(ux, uy): (f32, f32)| {
                let (px, py) = (rx * ux, ry * uy);
                (x + px * cos_r - py * sin_r, y + px * sin_r + py * cos_r)
            };
            let (c1x, c1y) = map(c1);
            let (c2x, c2y) = map(c2);
            let (ex, ey) = map((cos_b, sin_b));
            self.builder.cubic_to(c1x, c1y, c2x, c2y, ex, ey);
            self.current = Some((ex, ey));
            a = b;
        }
    }

    /// `arcTo()`.
    pub fn arc_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, r: f32) {
        if ![x1, y1, x2, y2, r].iter().all(|v| v.is_finite()) || r < 0.0 {
            return;
        }
        let Some((x0, y0)) = self.current else {
            self.move_to(x1, y1);
            return;
        };
        let (ax, ay) = (x0 - x1, y0 - y1);
        let (bx, by) = (x2 - x1, y2 - y1);
        let cross = ax * by - ay * bx;
        if (x0 == x1 && y0 == y1) || (x1 == x2 && y1 == y2) || r == 0.0 || cross.abs() < 1e-6 {
            self.line_to(x1, y1);
            return;
        }
        let (la, lb) = (ax.hypot(ay), bx.hypot(by));
        let (uax, uay) = (ax / la, ay / la);
        let (ubx, uby) = (bx / lb, by / lb);
        let cos_theta = uax * ubx + uay * uby;
        let theta = cos_theta.clamp(-1.0, 1.0).acos();
        let tangent = r / (theta / 2.0).tan();
        let (t1x, t1y) = (x1 + uax * tangent, y1 + uay * tangent);
        let (t2x, t2y) = (x1 + ubx * tangent, y1 + uby * tangent);
        // The center lies along the bisector, r away from the tangent
        // points.
        let (nx, ny) = if cross > 0.0 {
            (-uay, uax)
        } else {
            (uay, -uax)
        };
        let (cx, cy) = (t1x + nx * r, t1y + ny * r);
        let a0 = (t1y - cy).atan2(t1x - cx);
        let a1 = (t2y - cy).atan2(t2x - cx);
        self.line_to(t1x, t1y);
        self.arc(cx, cy, r, a0, a1, cross > 0.0);
    }

    /// Appends `other`, transformed.
    pub fn add_path(&mut self, other: &Path2d, transform: Transform) {
        if let Some(path) = other.builder.clone().finish()
            && let Some(path) = path.transform(transform)
        {
            self.builder.push_path(&path);
            if let Some((x, y)) = other.current {
                let mut p = Point::from_xy(x, y);
                transform.map_point(&mut p);
                self.current = Some((p.x, p.y));
            }
        }
    }

    /// Keep existing subpaths fixed in device space when the current
    /// transform changes. A Path2D argument, in contrast, stays in user space.
    fn rebase(&mut self, transform: Transform) {
        if self.current.is_none() || transform.is_identity() {
            return;
        }
        if let Some(path) = self.finish().and_then(|p| p.transform(transform)) {
            self.builder = PathBuilder::new();
            self.builder.push_path(&path);
        } else if let Some((x, y)) = self.current {
            let mut point = Point::from_xy(x, y);
            transform.map_point(&mut point);
            self.builder = PathBuilder::new();
            self.builder.move_to(point.x, point.y);
        }
        for (x, y) in [&mut self.start, &mut self.current].into_iter().flatten() {
            let mut p = Point::from_xy(*x, *y);
            transform.map_point(&mut p);
            *x = p.x;
            *y = p.y;
        }
    }

    pub fn finish(&self) -> Option<Path> {
        self.builder.clone().finish()
    }
}

/// What `measureText` reports.
#[derive(Clone, Copy, Debug, Default)]
pub struct TextMetrics {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub font_ascent: f32,
    pub font_descent: f32,
    pub left: f32,
    pub right: f32,
    pub alphabetic: f32,
    pub hanging: f32,
    pub em_ascent: f32,
    pub em_descent: f32,
}

/// A shaped line of text: glyphs with their font, placed from the
/// origin on the alphabetic baseline.
struct Shaped {
    glyphs: Vec<ShapedGlyph>,
    metrics: TextMetrics,
}

struct ShapedGlyph {
    font: parley::FontData,
    id: u32,
    x: f32,
    y: f32,
    size: f32,
    coords: Vec<skrifa::instance::NormalizedCoord>,
}

/// An isolated drawing group and the depth of its matching beginLayer.
struct Layer {
    parent: Pixmap,
    state: State,
    depth: usize,
    filter: String,
}

/// A canvas bitmap with its drawing state.
pub struct Canvas2d {
    /// Pixel access is a property of the bitmap, independent of the
    /// drawing state stack. Resizing creates a fresh, clean bitmap.
    pub origin_clean: bool,
    pub raster_space: ColorSpace,
    pub float16: bool,
    half: Option<Vec<[float16::f16; 4]>>,
    pixmap: Pixmap,
    state: State,
    stack: Vec<State>,
    layers: Vec<Layer>,
    path: Path2d,
    fonts: Arc<Mutex<Fonts>>,
    glyphs: crate::color_glyph::OutlineCache<Path, skrifa::instance::NormalizedCoord>,
}

fn bounded_size(w: u32, h: u32) -> (u32, u32) {
    if w > 32768 || h > 32768 || u64::from(w) * u64::from(h) > 16_777_216 {
        (1, 1)
    } else {
        (w.max(1), h.max(1))
    }
}
impl Canvas2d {
    /// A transparent black bitmap of `width × height` pixels (at least 1
    /// each).
    pub fn new(width: u32, height: u32) -> Self {
        let (width, height) = bounded_size(width, height);
        Self {
            origin_clean: true,
            raster_space: ColorSpace::Srgb,
            float16: false,
            half: None,
            pixmap: Pixmap::new(width.max(1), height.max(1)).expect("a non-empty pixmap"),
            state: State::default(),
            stack: Vec::new(),
            layers: Vec::new(),
            path: Path2d::default(),
            fonts: shared_fonts(),
            glyphs: crate::color_glyph::OutlineCache::new(),
        }
    }

    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    pub fn pixmap(&self) -> &Pixmap {
        self.layers
            .first()
            .map_or(&self.pixmap, |layer| &layer.parent)
    }

    pub fn has_layers(&self) -> bool {
        !self.layers.is_empty()
    }

    pub fn at_layer_boundary(&self) -> bool {
        self.layers
            .last()
            .is_some_and(|l| self.stack.len() == l.depth)
    }

    /// The current transform, path and styling remain available to the
    /// contents. The outer alpha, blend, shadow and filter apply once.
    pub fn begin_layer(&mut self, filter: String) -> bool {
        let (w, h) = (self.width(), self.height());
        if (self.layers.len() + 1) as u64 * u64::from(w) * u64::from(h) > 32 * 1024 * 1024 {
            return false;
        }
        let Some(layer) = Pixmap::new(w, h) else {
            return false;
        };
        self.layers.push(Layer {
            parent: std::mem::replace(&mut self.pixmap, layer),
            state: self.state.clone(),
            depth: self.stack.len(),
            filter,
        });
        self.state.global_alpha = 1.;
        self.state.alpha = true;
        self.state.composite = "source-over".into();
        self.state.blend = BlendMode::SourceOver;
        self.state.shadow = (0., 0., 0., Color::TRANSPARENT);
        self.state.filter = "none".into();
        true
    }

    pub fn end_layer(&mut self) -> bool {
        if !self.at_layer_boundary() {
            return false;
        }
        let layer = self.layers.pop().expect("matched layer");
        self.set_transform(layer.state.transform);
        self.state = layer.state;
        let mut source = std::mem::replace(&mut self.pixmap, layer.parent);
        crate::effects::apply(&mut source, &layer.filter, 1.);
        let alpha = self.state.global_alpha.clamp(0., 1.);
        let paint = Paint {
            blend_mode: self.state.blend,
            ..Default::default()
        };
        self.composite(
            None,
            paint,
            Transform::identity(),
            self.state.clip.clone(),
            |dest, paint, matrix, mask| {
                let settings = PixmapPaint {
                    opacity: alpha,
                    blend_mode: paint.blend_mode,
                    quality: tiny_skia::FilterQuality::Nearest,
                };
                dest.draw_pixmap(0, 0, source.as_ref(), &settings, matrix, mask);
            },
        );
        true
    }

    pub fn set_fonts(&mut self, fonts: Arc<Mutex<Fonts>>) {
        if !Arc::ptr_eq(&self.fonts, &fonts) {
            self.glyphs.clear();
            self.fonts = fonts;
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    pub fn path_mut(&mut self) -> &mut Path2d {
        &mut self.path
    }

    /// Clears everything: the bitmap, the state stack and the path (a
    /// size change, or `reset()`).
    pub fn reset(&mut self, width: u32, height: u32) {
        self.origin_clean = true;
        self.half = None;
        let (width, height) = bounded_size(width, height);
        self.pixmap = Pixmap::new(width, height).expect("a non-empty pixmap");
        let alpha = self.state.alpha;
        self.state = State::default();
        self.state.alpha = alpha;
        if !alpha {
            self.pixmap.fill(Color::BLACK);
        }
        self.stack.clear();
        self.layers.clear();
        self.path = Path2d::default();
    }

    pub fn save(&mut self) {
        self.stack.push(self.state.clone());
    }

    pub fn restore(&mut self) {
        if let Some(state) = self.stack.pop() {
            self.set_transform(state.transform);
            self.state = state;
        }
    }

    pub fn begin_path(&mut self) {
        self.path = Path2d::default();
    }

    // ---- transforms -----------------------------------------------------

    pub fn scale(&mut self, x: f32, y: f32) {
        self.concat(Transform::from_scale(x, y));
    }

    pub fn rotate(&mut self, angle: f32) {
        self.concat(Transform::from_rotate(angle.to_degrees()));
    }

    pub fn translate(&mut self, x: f32, y: f32) {
        self.concat(Transform::from_translate(x, y));
    }

    /// `transform(a, b, c, d, e, f)`.
    pub fn concat(&mut self, other: Transform) {
        if !transform_finite(&other) {
            return;
        }
        self.set_transform(self.state.transform.pre_concat(other));
    }

    pub fn set_transform(&mut self, t: Transform) {
        if transform_finite(&t) {
            if let Some(inverse) = t.invert() {
                self.path.rebase(inverse.pre_concat(self.state.transform));
            }
            self.state.transform = t;
        }
    }

    pub fn transform(&self) -> Transform {
        self.state.transform
    }

    // ---- painting -------------------------------------------------------

    fn sampling(&self) -> tiny_skia::FilterQuality {
        if self.state.smooth_images {
            tiny_skia::FilterQuality::Bilinear
        } else {
            tiny_skia::FilterQuality::Nearest
        }
    }

    /// A pattern can tile on only one axis. Limit the repeating shader to
    /// the transformed range of the source on the other axis.
    fn pattern_clip(&self, style: &Style) -> Option<Arc<Mask>> {
        let Style::Pattern {
            image,
            matrix,
            repeat_x,
            repeat_y,
            ..
        } = style
        else {
            return self.state.clip.clone();
        };
        if *repeat_x && *repeat_y {
            return self.state.clip.clone();
        }
        let w = self.width();
        let h = self.height();
        let mut mask = Mask::new(w, h)?;
        let transform = self.state.transform.pre_concat(matrix.get());
        let Some(inverse) = transform.invert() else {
            return Some(Arc::new(mask));
        };
        let mut corners = [
            Point::from_xy(0., 0.),
            Point::from_xy(w as f32, 0.),
            Point::from_xy(0., h as f32),
            Point::from_xy(w as f32, h as f32),
        ];
        inverse.map_points(&mut corners);
        let bounds = |get: fn(&Point) -> f32| {
            corners
                .iter()
                .map(get)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x - 1.), hi.max(x + 1.))
                })
        };
        let (left, right) = if *repeat_x {
            bounds(|p| p.x)
        } else {
            (0., image.width() as f32)
        };
        let (top, bottom) = if *repeat_y {
            bounds(|p| p.y)
        } else {
            (0., image.height() as f32)
        };
        if let Some(rect) = tiny_skia::Rect::from_ltrb(left, top, right, bottom) {
            mask.fill_path(
                &PathBuilder::from_rect(rect),
                FillRule::Winding,
                true,
                transform,
            );
            if let Some(existing) = &self.state.clip {
                for (out, old) in mask.data_mut().iter_mut().zip(existing.data()) {
                    *out = ((u16::from(*out) * u16::from(*old) + 127) / 255) as u8;
                }
            }
        }
        Some(Arc::new(mask))
    }

    fn paint_for<'a>(&self, style: &'a Style, texture: Option<&'a Pixmap>) -> Paint<'a> {
        let mut paint = Paint {
            anti_alias: true,
            blend_mode: self.state.blend,
            ..Paint::default()
        };
        let alpha = self.state.global_alpha.clamp(0.0, 1.0);
        if let Some(image) = texture {
            paint.shader = tiny_skia::Pattern::new(
                image.as_ref(),
                SpreadMode::Pad,
                tiny_skia::FilterQuality::Nearest,
                alpha,
                self.state.transform.invert().unwrap_or_default(),
            );
            return paint;
        }
        let stops = |stops: &[(f32, Color)]| -> Vec<GradientStop> {
            let mut out: Vec<GradientStop> = stops
                .iter()
                .map(|(offset, color)| {
                    let mut c = *color;
                    c.set_alpha(c.alpha() * alpha);
                    GradientStop::new(*offset, c)
                })
                .collect();
            if out.is_empty() {
                out.push(GradientStop::new(0.0, Color::TRANSPARENT));
            }
            if out.len() == 1 {
                let mut only = stops.first().map(|(_, c)| *c).unwrap_or(Color::TRANSPARENT);
                only.set_alpha(only.alpha() * alpha);
                out.push(GradientStop::new(1.0, only));
            }
            out
        };
        match style {
            Style::Color(color) => {
                let mut c = *color;
                c.set_alpha(c.alpha() * alpha);
                paint.set_color(c);
            }
            Style::Pattern { image, matrix, .. } => {
                paint.shader = tiny_skia::Pattern::new(
                    image.as_ref().as_ref(),
                    SpreadMode::Repeat,
                    self.sampling(),
                    alpha,
                    matrix.get(),
                );
            }
            Style::Linear {
                x0,
                y0,
                x1,
                y1,
                stops: s,
            } => {
                if x0 == x1 && y0 == y1 {
                    paint.set_color(Color::TRANSPARENT);
                    return paint;
                }
                paint.shader = LinearGradient::new(
                    Point::from_xy(*x0, *y0),
                    Point::from_xy(*x1, *y1),
                    stops(s),
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .unwrap_or(Shader::SolidColor(Color::TRANSPARENT));
            }
            Style::Radial {
                x0,
                y0,
                r0,
                x1,
                y1,
                r1,
                stops: s,
            } => {
                if x0 == x1 && y0 == y1 && r0 == r1 {
                    paint.set_color(Color::TRANSPARENT);
                    return paint;
                }
                paint.shader = RadialGradient::new(
                    Point::from_xy(*x0, *y0),
                    r0.max(0.0),
                    Point::from_xy(*x1, *y1),
                    r1.max(0.001),
                    stops(s),
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .unwrap_or(Shader::SolidColor(Color::TRANSPARENT));
            }
            Style::Conic { .. } => paint.set_color(Color::TRANSPARENT),
        }
        paint
    }

    fn stroke(&self) -> Stroke {
        let mut stroke = Stroke {
            width: self.state.line_width.max(0.0),
            miter_limit: self.state.miter_limit,
            line_cap: self.state.line_cap,
            line_join: self.state.line_join,
            dash: None,
        };
        if !self.state.dash.is_empty() {
            let mut dash = self.state.dash.clone();
            if dash.len() % 2 == 1 {
                let copy = dash.clone();
                dash.extend(copy);
            }
            stroke.dash = StrokeDash::new(dash, self.state.dash_offset);
        }
        stroke
    }

    pub fn fill_path(&mut self, path: &Path2d, even_odd: bool) {
        let Some(path) = path.finish() else {
            return;
        };
        let rule = if even_odd {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        };
        let style = self.state.fill.clone();
        let texture = self.gradient_texture(&style);
        let paint = self.paint_for(&style, texture.as_ref());
        let transform = self.state.transform;
        let mask = self.pattern_clip(&style);
        self.composite(
            Samples::from_style(&style, self.state.float_fill, transform.is_identity()),
            paint,
            transform,
            mask,
            |pix, paint, t, clip| pix.fill_path(&path, paint, rule, t, clip),
        );
    }

    pub fn stroke_path(&mut self, path: &Path2d) {
        let Some(path) = path.finish() else {
            return;
        };
        if self.state.line_width <= 0.0 {
            return;
        }
        let style = self.state.stroke.clone();
        let texture = self.gradient_texture(&style);
        let paint = self.paint_for(&style, texture.as_ref());
        let stroke = self.stroke();
        let transform = self.state.transform;
        let mask = self.pattern_clip(&style);
        self.composite(
            Samples::from_style(&style, self.state.float_stroke, transform.is_identity()),
            paint,
            transform,
            mask,
            |pix, paint, t, clip| pix.stroke_path(&path, paint, &stroke, t, clip),
        );
    }

    /// Fills the current path.
    pub fn fill(&mut self, even_odd: bool) {
        let path = self.path.clone();
        self.fill_path(&path, even_odd);
    }

    pub fn stroke_current(&mut self) {
        let path = self.path.clone();
        self.stroke_path(&path);
    }

    /// Intersects the clip with `path` (the current path when `None`).
    pub fn clip(&mut self, path: Option<&Path2d>, even_odd: bool) {
        let path = match path {
            Some(p) => p.clone(),
            None => self.path.clone(),
        };
        let rule = if even_odd {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        };
        let mut mask = match &self.state.clip {
            Some(existing) => (**existing).clone(),
            None => {
                Mask::new(self.pixmap.width(), self.pixmap.height()).expect("a mask of the bitmap")
            }
        };
        match path.finish() {
            Some(device) if self.state.clip.is_some() => {
                mask.intersect_path(&device, rule, true, self.state.transform);
            }
            Some(device) => mask.fill_path(&device, rule, true, self.state.transform),
            // An empty path clips everything away.
            None => mask.clear(),
        }
        self.state.clip = Some(Arc::new(mask));
    }

    pub fn clear_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let mut path = Path2d::default();
        path.rect(x, y, w, h);
        let Some(path) = path.finish() else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color(if self.state.alpha {
            Color::TRANSPARENT
        } else {
            Color::BLACK
        });
        paint.blend_mode = BlendMode::Source;
        paint.anti_alias = false;
        let transform = self.state.transform;
        let mask = self.state.clip.clone();
        if self.half.is_some() {
            if let Some(mut coverage) = Pixmap::new(self.width(), self.height()) {
                let mut ink = paint.clone();
                ink.set_color(Color::WHITE);
                coverage.fill_path(&path, &ink, FillRule::Winding, transform, mask.as_deref());
                self.composite_half(&coverage, Samples::Solid([0.; 4]), BlendMode::Source, 1.);
            } else {
                self.half = None;
            }
        }
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, transform, mask.as_deref());
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let mut path = Path2d::default();
        path.rect(x, y, w, h);
        self.fill_path(&path, false);
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if w == 0. && h == 0. {
            return;
        }
        let mut path = Path2d::default();
        // A single zero dimension still produces a closed subpath:
        // lineJoin determines its endpoints.
        path.rect(x, y, w, h);
        self.stroke_path(&path);
    }

    /// Whether the device point is inside the path (the current one when
    /// `None`) under the current transform.
    pub fn is_point_in_path(&self, path: Option<&Path2d>, x: f32, y: f32, even_odd: bool) -> bool {
        let path = match path {
            Some(p) => p.finish(),
            None => self.path.finish(),
        };
        let Some(path) = path.and_then(|p| p.transform(self.state.transform)) else {
            return false;
        };
        point_in_path(&path, x, y, even_odd)
    }

    pub fn is_point_in_stroke(&self, path: Option<&Path2d>, x: f32, y: f32) -> bool {
        let path = match path {
            Some(p) => p.finish(),
            None => self.path.finish(),
        };
        let Some(path) = path else {
            return false;
        };
        let stroke = self.stroke();
        let Some(outline) = path.stroke(&stroke, 1.0) else {
            return false;
        };
        let Some(outline) = outline.transform(self.state.transform) else {
            return false;
        };
        point_in_path(&outline, x, y, false)
    }

    // ---- text -----------------------------------------------------------

    fn shape(&mut self, text: &str) -> Shaped {
        let font = self.state.font.clone();
        let fonts = self.fonts.clone();
        let mut fonts = fonts.lock().unwrap_or_else(|e| e.into_inner());
        let Fonts { font_cx, layout_cx } = &mut *fonts;
        // Canvas text is one line: breaks and tabs become spaces.
        let text: String = text
            .chars()
            .filter(|&c| c != '\0')
            .map(|c| {
                if matches!(c, '\t' | '\n' | '\r' | '\u{c}') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let mut builder = layout_cx.ranged_builder(font_cx, &text, 1.0, true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::List(
            std::borrow::Cow::Owned(font.families.clone()),
        )));
        builder.push_default(StyleProperty::FontSize(font.size));
        use catpaw_text::parley::style::{FontFeatures, FontWidth};
        let ratio = match self.state.font_stretch {
            "ultra-condensed" => 0.5,
            "extra-condensed" => 0.625,
            "condensed" => 0.75,
            "semi-condensed" => 0.875,
            "semi-expanded" => 1.125,
            "expanded" => 1.25,
            "extra-expanded" => 1.5,
            "ultra-expanded" => 2.0,
            _ => 1.0,
        };
        builder.push_default(StyleProperty::FontWidth(FontWidth::from_ratio(ratio)));
        let mut features = Vec::new();
        match (self.state.font_kerning, self.state.text_rendering) {
            ("none", _) | ("auto", "optimizeSpeed") => features.push(r#""kern" 0"#),
            ("normal", _) | ("auto", "optimizeLegibility") => features.push(r#""kern" 1"#),
            _ => {}
        }
        if self.state.text_rendering == "optimizeSpeed" {
            features.push(r#""liga" 0"#);
        }
        match self.state.font_caps {
            "small-caps" => features.push(r#""smcp""#),
            "all-small-caps" => features.push(r#""smcp", "c2sc""#),
            "petite-caps" => features.push(r#""pcap""#),
            "all-petite-caps" => features.push(r#""pcap", "c2pc""#),
            "unicase" => features.push(r#""unic""#),
            "titling-caps" => features.push(r#""titl""#),
            _ => {}
        }
        if !features.is_empty() {
            builder.push_default(StyleProperty::FontFeatures(FontFeatures::Source(
                std::borrow::Cow::Owned(features.join(", ")),
            )));
        }
        builder.push_default(StyleProperty::LetterSpacing(
            self.state.letter_spacing.resolve(font.size),
        ));
        builder.push_default(StyleProperty::WordSpacing(
            self.state.word_spacing.resolve(font.size),
        ));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(font.weight)));
        builder.push_default(StyleProperty::FontStyle(if font.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        }));
        builder.push_default(StyleProperty::Brush(Brush::default()));
        let mut layout: parley::Layout<Brush> = builder.build(&text);
        layout.break_all_lines(None);
        layout.align(Alignment::Start, AlignmentOptions::default());
        let mut glyphs = Vec::new();
        let mut metrics = TextMetrics::default();
        if let Some(line) = layout.lines().next() {
            let line_metrics = line.metrics();
            metrics.font_ascent = line_metrics.ascent;
            metrics.font_descent = line_metrics.descent;
            metrics.ascent = line_metrics.ascent;
            metrics.descent = line_metrics.descent;
            let baseline = line_metrics.baseline;
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let font = run.run().font().clone();
                let size = run.run().font_size();
                let coords: Vec<skrifa::instance::NormalizedCoord> = run
                    .run()
                    .normalized_coords()
                    .iter()
                    .map(|c| skrifa::instance::NormalizedCoord::from_bits(*c))
                    .collect();
                for glyph in run.positioned_glyphs() {
                    glyphs.push(ShapedGlyph {
                        font: font.clone(),
                        id: glyph.id,
                        x: glyph.x,
                        y: glyph.y - baseline,
                        size,
                        coords: coords.clone(),
                    });
                }
            }
            // Parley uses a synthetic space to obtain a baseline for an
            // empty run. Preserve those metrics without exposing its width.
            metrics.width = if text.is_empty() {
                0.
            } else {
                layout.full_width()
            };
            let sum = metrics.font_ascent + metrics.font_descent;
            metrics.em_ascent = if sum > 0. {
                font.size * metrics.font_ascent / sum
            } else {
                font.size * 0.8
            };
            metrics.em_descent = font.size - metrics.em_ascent;
            metrics.hanging = metrics.font_ascent * 0.8;
        }
        Shaped { glyphs, metrics }
    }

    fn glyph_path(
        &mut self,
        font: &parley::FontData,
        glyph: u32,
        size: f32,
        coords: &[skrifa::instance::NormalizedCoord],
    ) -> Option<Path> {
        use skrifa::MetadataProvider as _;
        let key = (font.data.id(), font.index, glyph, size.to_bits());
        let cache = self.glyphs.at(coords);
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
        let path = (|| {
            let font_ref = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
            let outline = font_ref.outline_glyphs().get(skrifa::GlyphId::new(glyph))?;
            let mut pen = crate::PathPen {
                builder: PathBuilder::new(),
            };
            outline
                .draw(
                    skrifa::outline::DrawSettings::unhinted(
                        skrifa::instance::Size::new(size),
                        skrifa::instance::LocationRef::new(coords),
                    ),
                    &mut pen,
                )
                .ok()?;
            pen.builder.finish()
        })();
        cache.insert(key, path.clone());
        path
    }

    /// Where a line of `width` starts and sits for the text alignment and
    /// baseline.
    fn text_offsets(&self, metrics: &TextMetrics) -> (f32, f32) {
        let rtl = self.state.direction_rtl;
        let dx = match self.state.text_align {
            TextAlign::Left => 0.0,
            TextAlign::Right => -metrics.width,
            TextAlign::Center => -metrics.width / 2.0,
            TextAlign::Start => {
                if rtl {
                    -metrics.width
                } else {
                    0.0
                }
            }
            TextAlign::End => {
                if rtl {
                    0.0
                } else {
                    -metrics.width
                }
            }
        };
        let dy = match self.state.text_baseline {
            TextBaseline::Alphabetic => 0.0,
            TextBaseline::Top => metrics.em_ascent,
            TextBaseline::Hanging => metrics.hanging,
            TextBaseline::Middle => (metrics.em_ascent - metrics.em_descent) / 2.0,
            TextBaseline::Bottom => -metrics.em_descent,
            TextBaseline::Ideographic => -metrics.font_descent,
        };
        (dx, dy)
    }

    /// Draws `text` with its anchor at `(x, y)`, filled or stroked.
    pub fn draw_text(&mut self, text: &str, x: f32, y: f32, max_width: Option<f32>, stroke: bool) {
        if text.is_empty() || !(x.is_finite() && y.is_finite()) {
            return;
        }
        // Shaping and rasterizing a transparent source cannot affect
        // ordinary source-over pixels. Other compositing operations (such
        // as copy) can still clear the destination and must proceed.
        if self.state.blend == BlendMode::SourceOver && self.state.filter == "none" {
            let style = if stroke {
                &self.state.stroke
            } else {
                &self.state.fill
            };
            if self.state.global_alpha == 0. || style.transparent() {
                return;
            }
        }
        let shaped = self.shape(text);
        let (dx, dy) = self.text_offsets(&shaped.metrics);
        let squeeze = match max_width {
            Some(max) if max.is_finite() && max > 0.0 && shaped.metrics.width > max => {
                max / shaped.metrics.width
            }
            Some(max) if !(max.is_finite() && max > 0.0) => return,
            _ => 1.0,
        };
        let base = self
            .state
            .transform
            .pre_concat(Transform::from_translate(x, y))
            .pre_concat(Transform::from_scale(squeeze, 1.0))
            .pre_concat(Transform::from_translate(dx, dy));
        let style = if stroke {
            self.state.stroke.clone()
        } else {
            self.state.fill.clone()
        };
        let texture = self.gradient_texture(&style);
        let paint = self.paint_for(&style, texture.as_ref());
        let stroke_style = self.stroke();
        let mask = self.pattern_clip(&style);
        let mut glyphs = Vec::new();
        let mut last = None;
        let mut colors = None;
        for glyph in &shaped.glyphs {
            let key = (glyph.font.data.id(), glyph.font.index);
            if last != Some(key) {
                colors = crate::color_glyph::ColorLayers::new(&glyph.font, None);
                last = Some(key);
            }
            for (outline, tint) in crate::color_glyph::outlines(colors.as_ref(), glyph.id) {
                if let Some(path) = self.glyph_path(&glyph.font, outline, glyph.size, &glyph.coords)
                {
                    glyphs.push((path, glyph.x, glyph.y, tint));
                }
            }
        }
        let alpha = self.state.global_alpha.clamp(0., 1.);
        if !glyphs.is_empty() {
            let sample = if stroke {
                self.state.float_stroke
            } else {
                self.state.float_fill
            };
            self.composite(
                Samples::from_style(&style, sample, base.is_identity()),
                paint,
                base,
                mask,
                |pix, paint, base, clip| {
                    for (path, x, y, tint) in &glyphs {
                        let transform = base.pre_concat(Transform::from_translate(*x, *y));
                        if stroke {
                            pix.stroke_path(path, paint, &stroke_style, transform, clip);
                        } else {
                            let layer = tint.map(|mut color| {
                                color.0[3] *= alpha;
                                let mut layer = color.paint();
                                layer.blend_mode = paint.blend_mode;
                                layer
                            });
                            pix.fill_path(
                                path,
                                layer.as_ref().unwrap_or(paint),
                                FillRule::Winding,
                                transform,
                                clip,
                            );
                        }
                    }
                },
            );
        }
    }

    pub fn measure_text(&mut self, text: &str) -> TextMetrics {
        let shaped = self.shape(text);
        let mut metrics = shaped.metrics;
        // Bounds from the glyph outlines, when there are any.
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        let mut last = None;
        let mut colors = None;
        for glyph in &shaped.glyphs {
            let key = (glyph.font.data.id(), glyph.font.index);
            if last != Some(key) {
                colors = crate::color_glyph::ColorLayers::new(&glyph.font, None);
                last = Some(key);
            }
            for (outline, _) in crate::color_glyph::outlines(colors.as_ref(), glyph.id) {
                if let Some(path) = self.glyph_path(&glyph.font, outline, glyph.size, &glyph.coords)
                {
                    let b = path.bounds();
                    left = left.min(glyph.x + b.left());
                    right = right.max(glyph.x + b.right());
                    top = top.min(glyph.y + b.top());
                    bottom = bottom.max(glyph.y + b.bottom());
                }
            }
        }
        let (dx, dy) = self.text_offsets(&metrics);
        if left.is_finite() {
            metrics.left = -(left + dx);
            metrics.right = right + dx;
            metrics.ascent = -top - dy;
            metrics.descent = bottom + dy;
        } else {
            metrics.ascent = 0.;
            metrics.descent = 0.;
        }
        metrics.font_ascent -= dy;
        metrics.font_descent += dy;
        metrics.em_ascent -= dy;
        metrics.em_descent += dy;
        metrics.hanging -= dy;
        metrics.alphabetic = -dy;
        metrics
    }

    // ---- images ---------------------------------------------------------

    /// Draws the `(sx, sy, sw, sh)` part of `source` into `(dx, dy, dw, dh)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_image(
        &mut self,
        source: &Pixmap,
        precise: Option<&FloatImage>,
        sx: f32,
        sy: f32,
        sw: f32,
        sh: f32,
        dx: f32,
        dy: f32,
        dw: f32,
        dh: f32,
    ) {
        if ![sx, sy, sw, sh, dx, dy, dw, dh]
            .iter()
            .all(|v| v.is_finite())
            || sw == 0.
            || sh == 0.
            || dw == 0.
            || dh == 0.
        {
            return;
        }
        // Negative sizes extend in the opposite direction without mirroring.
        // Clip both rectangles proportionally, retaining fractional offsets.
        let span = |at: f32, n: f32| (at.min(at + n), n.abs());
        let (sx, sw) = span(sx, sw);
        let (sy, sh) = span(sy, sh);
        let (dx, dw) = span(dx, dw);
        let (dy, dh) = span(dy, dh);
        let kx = dw / sw;
        let ky = dh / sh;
        let x = dx - sx * kx;
        let y = dy - sy * ky;
        let Some(rect) = tiny_skia::Rect::from_ltrb(
            dx.max(x),
            dy.max(y),
            (dx + dw).min(x + source.width() as f32 * kx),
            (dy + dh).min(y + source.height() as f32 * ky),
        ) else {
            return;
        };
        let shader = tiny_skia::Pattern::new(
            source.as_ref(),
            SpreadMode::Pad,
            self.sampling(),
            self.state.global_alpha.clamp(0., 1.),
            Transform::from_row(kx, 0., 0., ky, x, y),
        );
        let paint = Paint {
            shader,
            blend_mode: self.state.blend,
            anti_alias: true,
            ..Paint::default()
        };
        let exact = precise.filter(|_| {
            self.state.transform.is_identity()
                && kx == 1.
                && ky == 1.
                && x.fract() == 0.
                && y.fract() == 0.
        });
        self.composite(
            exact.map(|image| Samples::Image(image, x as i32, y as i32)),
            paint,
            self.state.transform,
            self.state.clip.clone(),
            |pix, paint, t, clip| pix.fill_rect(rect, paint, t, clip),
        );
    }

    /// Clearing a transferred bitmap must not reset the drawing state.
    pub fn replace_bitmap(&mut self, bitmap: Pixmap) {
        self.half = None;
        self.pixmap = bitmap;
    }
    pub fn clear_bitmap(&mut self) {
        self.half = None;
        self.pixmap.fill(if self.state.alpha {
            Color::TRANSPARENT
        } else {
            Color::BLACK
        });
    }

    /// The pixels of a rectangle as straight-alpha RGBA, row by row;
    /// transparent black outside the bitmap.
    pub fn image_data(&self, x: i32, y: i32, w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
        for row in 0..h {
            for col in 0..w {
                let (px, py) = (x.saturating_add(col as i32), y.saturating_add(row as i32));
                if px < 0 || py < 0 || px as u32 >= self.width() || py as u32 >= self.height() {
                    continue;
                }
                let Some(pixel) = self.pixmap.pixel(px as u32, py as u32) else {
                    continue;
                };
                let c = pixel.demultiply();
                let i = ((row * w + col) * 4) as usize;
                out[i] = c.red();
                out[i + 1] = c.green();
                out[i + 2] = c.blue();
                out[i + 3] = c.alpha();
            }
        }
        out
    }

    /// Writes straight-alpha RGBA pixels at `(x, y)`, replacing what was
    /// there (no blending, transform or clip, as `putImageData` does).
    pub fn put_image_data(&mut self, data: &[u8], w: u32, h: u32, x: i32, y: i32) {
        if w == 0 || h == 0 || data.len() < (w as usize) * (h as usize) * 4 {
            return;
        }
        if x >= self.width() as i32
            || y >= self.height() as i32
            || i64::from(x) + i64::from(w) <= 0
            || i64::from(y) + i64::from(h) <= 0
        {
            return;
        }
        let Some(mut part) = Pixmap::new(w, h) else {
            return;
        };
        let pixels = part.pixels_mut();
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let c = tiny_skia::ColorU8::from_rgba(
                data[i * 4],
                data[i * 4 + 1],
                data[i * 4 + 2],
                data[i * 4 + 3],
            );
            *pixel = c.premultiply();
        }
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::Source,
            quality: tiny_skia::FilterQuality::Nearest,
        };
        self.pixmap
            .draw_pixmap(x, y, part.as_ref(), &paint, Transform::identity(), None);
    }

    pub fn snapshot_in(&self, space: ColorSpace) -> std::borrow::Cow<'_, Pixmap> {
        if space == self.raster_space {
            return std::borrow::Cow::Borrowed(self.pixmap());
        }
        let mut image = self.pixmap().clone();
        convert_pixmap(&mut image, self.raster_space, space);
        std::borrow::Cow::Owned(image)
    }

    pub fn to_png(&self) -> Vec<u8> {
        self.snapshot_in(ColorSpace::Srgb)
            .encode_png()
            .expect("PNG encoding of an in-memory pixmap")
    }
}

fn transform_finite(t: &Transform) -> bool {
    [t.sx, t.kx, t.ky, t.sy, t.tx, t.ty]
        .iter()
        .all(|v| v.is_finite())
}

/// Point-in-path by crossing count over the flattened path.
fn point_in_path(path: &Path, x: f32, y: f32, even_odd: bool) -> bool {
    let mut winding = 0i32;
    let mut crossings = 0u32;
    let mut start = Point::zero();
    let mut last = Point::zero();
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    let mut on_edge = false;
    let mut edge = |a: Point, b: Point| {
        if a != b
            && x >= a.x.min(b.x)
            && x <= a.x.max(b.x)
            && y >= a.y.min(b.y)
            && y <= a.y.max(b.y)
        {
            let dx = f64::from(b.x) - f64::from(a.x);
            let dy = f64::from(b.y) - f64::from(a.y);
            on_edge |= (f64::from(x) - f64::from(a.x)) * dy == (f64::from(y) - f64::from(a.y)) * dx;
        }
        if (a.y > y) != (b.y > y) {
            let t = (y - a.y) / (b.y - a.y);
            let ix = a.x + t * (b.x - a.x);
            if ix > x {
                crossings += 1;
                winding += if b.y > a.y { 1 } else { -1 };
            }
        }
    };
    for segment in path.segments() {
        use tiny_skia::PathSegment;
        match segment {
            PathSegment::MoveTo(p) => {
                if last != start {
                    edge(last, start);
                }
                start = p;
                last = p;
            }
            PathSegment::LineTo(p) => {
                edge(last, p);
                last = p;
            }
            PathSegment::QuadTo(c, p) => {
                let mut prev = last;
                for i in 1..=8 {
                    let t = i as f32 / 8.0;
                    let mt = 1.0 - t;
                    let q = Point::from_xy(
                        mt * mt * last.x + 2.0 * mt * t * c.x + t * t * p.x,
                        mt * mt * last.y + 2.0 * mt * t * c.y + t * t * p.y,
                    );
                    edge(prev, q);
                    prev = q;
                }
                last = p;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let mut prev = last;
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let mt = 1.0 - t;
                    let q = Point::from_xy(
                        mt * mt * mt * last.x
                            + 3.0 * mt * mt * t * c1.x
                            + 3.0 * mt * t * t * c2.x
                            + t * t * t * p.x,
                        mt * mt * mt * last.y
                            + 3.0 * mt * mt * t * c1.y
                            + 3.0 * mt * t * t * c2.y
                            + t * t * t * p.y,
                    );
                    edge(prev, q);
                    prev = q;
                }
                last = p;
            }
            PathSegment::Close => {
                edge(last, start);
                last = start;
            }
        }
    }
    if last != start {
        edge(last, start);
    }
    if on_edge {
        true
    } else if even_odd {
        crossings % 2 == 1
    } else {
        winding != 0
    }
}
