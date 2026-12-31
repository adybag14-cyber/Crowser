//! Painting for CatPaw: a laid-out box tree drawn with tiny-skia, for
//! screenshots.
//!
//! What is drawn, in order: the canvas background (the root element's, or
//! the body's), then each box's background and borders followed by its
//! content, in tree order with positioned boxes after their static
//! siblings; text comes from Parley's glyph runs through skrifa outlines.
//! Overflow that is hidden, clipped or scrolled clips its descendants to
//! the padding box. Form controls show what the page says they hold (see
//! [`controls`]). Applies z-index, affine transforms and group opacity.
//!
//! Only what can show is drawn: backgrounds, borders, glyphs and bitmaps
//! that miss the output or the clip are skipped, as is everything inside a
//! clip that misses the output. Clips are rectangles, so one mask buffer
//! the size of the output serves them all: opaque, with a clip cut into it
//! only around a draw that crosses the clip's edge.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Fast non-cryptographic hasher for internal glyph/outline caches.
#[derive(Default)]
struct FastHasher(u64);

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517cc1b727220a95);
        }
        self.0 = h;
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(i)).wrapping_mul(0x517cc1b727220a95);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95);
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(i)).wrapping_mul(0x517cc1b727220a95);
    }
}

type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FastHasher>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphMaskKey {
    font_id: u64,
    font_index: u32,
    glyph: u32,
    size_bits: u32,
    scale_bits: u32,
    sub_xy: u8,
}

struct CachedGlyphMask {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    alpha: Box<[u8]>,
}

const MAX_CACHED_GLYPH_MASKS: usize = 4096;

thread_local! {
    static GLYPH_MASKS: RefCell<FastMap<GlyphMaskKey, Option<Rc<CachedGlyphMask>>>> =
        RefCell::new(FastMap::default());
}

fn blit_glyph_mask(
    pixmap: &mut Pixmap,
    mask: &CachedGlyphMask,
    dx: i32,
    dy: i32,
    color: Rgba,
) {
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let mw = mask.width as i32;
    let mh = mask.height as i32;
    let x0 = dx.max(0);
    let y0 = dy.max(0);
    let x1 = (dx + mw).min(pw);
    let y1 = (dy + mh).min(ph);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let [rf, gf, bf, af] = color.0;
    let r = (rf.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let g = (gf.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let b = (bf.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let a = (af.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    if a == 0 {
        return;
    }
    let stride = pixmap.width() as usize * 4;
    let m_stride = mask.width as usize;
    let dst = pixmap.data_mut();
    let src = &mask.alpha;
    let sx0 = (x0 - dx) as usize;
    let cols = (x1 - x0) as usize;
    if a == 255 && r == 0 && g == 0 && b == 0 {
        // Ultra-fast path for opaque black text (the dominant case).
        for y in y0..y1 {
            let sy = (y - dy) as usize;
            let srow = &src[sy * m_stride + sx0..sy * m_stride + sx0 + cols];
            let drow = &mut dst[y as usize * stride + x0 as usize * 4
                ..y as usize * stride + x1 as usize * 4];
            for (cov, px) in srow.iter().copied().zip(drow.chunks_exact_mut(4)) {
                if cov == 0 {
                    continue;
                }
                if cov == 255 {
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                    px[3] = 255;
                } else {
                    let inv = 255 - u32::from(cov);
                    px[0] = ((u32::from(px[0]) * inv + 127) / 255) as u8;
                    px[1] = ((u32::from(px[1]) * inv + 127) / 255) as u8;
                    px[2] = ((u32::from(px[2]) * inv + 127) / 255) as u8;
                    if px[3] != 255 {
                        px[3] = (u32::from(cov) + (u32::from(px[3]) * inv + 127) / 255).min(255)
                            as u8;
                    }
                }
            }
        }
        return;
    }
    let (ru, gu, bu, au) = (u32::from(r), u32::from(g), u32::from(b), u32::from(a));
    for y in y0..y1 {
        let sy = (y - dy) as usize;
        let srow = &src[sy * m_stride + sx0..sy * m_stride + sx0 + cols];
        let drow = &mut dst
            [y as usize * stride + x0 as usize * 4..y as usize * stride + x1 as usize * 4];
        for (cov, px) in srow.iter().copied().zip(drow.chunks_exact_mut(4)) {
            if cov == 0 {
                continue;
            }
            let ea = if a == 255 {
                u32::from(cov)
            } else {
                (au * u32::from(cov) + 127) / 255
            };
            if ea == 0 {
                continue;
            }
            if ea == 255 {
                px[0] = r;
                px[1] = g;
                px[2] = b;
                px[3] = 255;
            } else {
                let inv = 255 - ea;
                let sr = (ru * ea + 127) / 255;
                let sg = (gu * ea + 127) / 255;
                let sb = (bu * ea + 127) / 255;
                px[0] = (sr + (u32::from(px[0]) * inv + 127) / 255).min(255) as u8;
                px[1] = (sg + (u32::from(px[1]) * inv + 127) / 255).min(255) as u8;
                px[2] = (sb + (u32::from(px[2]) * inv + 127) / 255).min(255) as u8;
                px[3] = (ea + (u32::from(px[3]) * inv + 127) / 255).min(255) as u8;
            }
        }
    }
}

use catpaw_dom::{Dom, NodeId};
use catpaw_layout::{BoxId, BoxKind, LayoutTree, Rect};
use catpaw_text::parley::{self, PositionedLayoutItem};
use catpaw_text::skrifa::{self, MetadataProvider as _};
use style::color::{AbsoluteColor, ColorSpace};
use style::properties::ComputedValues;
use style::values::computed::TextDecorationLine;
use style::values::specified::box_::Overflow;
pub use tiny_skia::Pixmap;
use tiny_skia::{FillRule, Mask, Paint, Path, PathBuilder, Transform};

pub use tiny_skia;

/// SVGs need the resolved image viewport before they can be rasterized.
/// The render callback receives CSS lengths followed by device pixel sizes.
#[derive(Clone)]
pub enum BackgroundImage {
    Raster(Rc<Pixmap>),
    Vector {
        width: Option<f32>,
        height: Option<f32>,
        ratio: Option<f32>,
        /// For a URL with an SVG fragment, retain the validated element
        /// kind, child markup and whether the element has shape children.
        fragment: Option<(String, Rc<str>, bool)>,
        render: Rc<dyn Fn(f32, f32, u32, u32) -> Option<Pixmap>>,
    },
}

mod annotations;
mod backgrounds;
pub mod canvas;
mod color_glyph;
mod contour;
pub mod controls;
mod decoration;
mod effects;
mod fragment_effects;
mod gaps;
mod geometry;
mod inline;
mod projection;
mod shadows;

pub use controls::{ControlFace, ControlFaces, Gauge};

/// What to paint.
#[derive(Clone, Debug)]
pub struct Options {
    /// Size of the output, in CSS pixels.
    pub width: u32,
    pub height: u32,
    /// The document coordinates at the output's top-left corner.
    pub scroll: (f32, f32),
    /// Device pixels per CSS pixel.
    pub scale: f32,
}

/// The bitmap behind a replaced element (a canvas), if it has one; asked
/// for only when the element can show.
pub type ReplacedContent<'a> = &'a dyn Fn(NodeId) -> Option<std::sync::Arc<Pixmap>>;

/// A selected interval in untransformed text coordinates, already
/// ordered by highlight priority and registration order.
pub struct TextHighlight {
    pub owner: BoxId,
    pub node: NodeId,
    pub rect: Rect,
    foreground: Rgba,
    background: Rgba,
    decoration: Option<style::servo_arc::Arc<ComputedValues>>,
}
impl TextHighlight {
    pub fn new(
        owner: BoxId,
        node: NodeId,
        rect: Rect,
        style: Option<style::servo_arc::Arc<ComputedValues>>,
    ) -> Self {
        let (foreground, background) = match style.as_deref() {
            Some(s) => (text_color(s), background_color(s)),
            None => (Rgba([1., 1., 1., 1.]), Rgba([0.2, 0.4, 0.8, 1.])),
        };
        Self {
            owner,
            node,
            rect,
            foreground,
            background,
            decoration: style.filter(|s| !s.get_text().text_decoration_line.is_empty()),
        }
    }
}

pub type FragmentEffect = fn(&[u8], &mut Pixmap, Transform, Option<&str>) -> bool;

/// What the page knows that the tree does not: the bitmaps of replaced
/// elements, what form controls hold, and which element has focus.
#[derive(Clone, Copy)]
pub struct Content<'a> {
    pub fragment_effect: Option<FragmentEffect>,
    pub replaced: ReplacedContent<'a>,
    pub vector: &'a dyn Fn(NodeId) -> Option<(BackgroundImage, f32)>,
    pub background: &'a dyn Fn(&str) -> Option<BackgroundImage>,
    pub controls: ControlFaces<'a>,
    pub focused: Option<NodeId>,
    pub highlights: &'a [TextHighlight],
}

impl<'a> Content<'a> {
    /// Bitmaps only: controls show nothing, nothing has focus.
    pub fn bitmaps(replaced: ReplacedContent<'a>) -> Self {
        Self {
            replaced,
            vector: &|_| None,
            fragment_effect: None,
            background: &|_| None,
            controls: &|_| None,
            focused: None,
            highlights: &[],
        }
    }
}

/// Paints the tree into a pixmap of `options.width × options.height` CSS
/// pixels (times the scale), white where nothing is drawn.
pub fn render(tree: &LayoutTree, dom: &Dom, options: &Options) -> Pixmap {
    render_with(tree, dom, options, &|_| None)
}

/// `render`, with the bitmaps of replaced elements drawn in their content
/// boxes.
pub fn render_with(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    replaced: ReplacedContent<'_>,
) -> Pixmap {
    render_content(tree, dom, options, &Content::bitmaps(replaced))
}

/// `render`, with what the page knows of replaced elements, controls and
/// focus.
pub fn render_content(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
) -> Pixmap {
    render_counting(tree, dom, options, content).0
}

/// `render_content`, encoded as PNG.
pub fn render_png_content(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
) -> Vec<u8> {
    encode_png(render_content(tree, dom, options, content))
}

/// `render`, encoded as PNG.
pub fn render_png(tree: &LayoutTree, dom: &Dom, options: &Options) -> Vec<u8> {
    render_png_with(tree, dom, options, &|_| None)
}

/// `render_with`, encoded as PNG.
pub fn render_png_with(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    replaced: ReplacedContent<'_>,
) -> Vec<u8> {
    encode_png(render_with(tree, dom, options, replaced))
}

/// A pixmap as PNG, byte for byte what `Pixmap::encode_png` writes, with
/// the pixels demultiplied where they are rather than in a copy (a
/// full-page screenshot's pixmap is tens of megabytes).
pub fn encode_png(pixmap: Pixmap) -> Vec<u8> {
    let (width, height) = (pixmap.width(), pixmap.height());
    let pixels = pixmap.take_demultiplied();
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .expect("PNG encoding of an in-memory pixmap");
        writer
            .write_image_data(&pixels)
            .expect("PNG encoding of an in-memory pixmap");
    }
    data
}

/// `render_with`, with counts of the work it did.
fn render_counting(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
) -> (Pixmap, Stats) {
    paint_surface(tree, dom, options, content, false, None)
}

/// An embedded document contributes pixels to its parent. Transparent
/// areas keep their alpha until the top-level page is composited.
pub fn render_embedded(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
) -> Pixmap {
    paint_surface(tree, dom, options, content, true, None).0
}

/// A transition surface contains one named subtree or the page without
/// those subtrees. Each box is drawn in exactly one layer.
pub struct TransitionLayer<'a> {
    pub owner: Option<NodeId>,
    pub named: &'a HashSet<NodeId>,
}

pub fn transition_layer(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
    layer: TransitionLayer<'_>,
) -> Pixmap {
    paint_surface(tree, dom, options, content, true, Some(layer)).0
}

thread_local! {
    static PIXEL_BUF: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Returns a pixel buffer to the current thread's reuse slot so repeated
/// captures avoid repeated large-page faults.
pub fn recycle_pixel_buffer(mut buf: Vec<u8>) {
    if buf.capacity() <= 8 * 1024 * 1024 {
        buf.clear();
        PIXEL_BUF.with(|slot| {
            let mut current = slot.borrow_mut();
            if buf.capacity() > current.capacity() || current.is_empty() {
                *current = buf;
            }
        });
    }
}

/// Releases thread-local rasterizer caches when a browser goes idle.
pub fn clear_caches() {
    GLYPH_MASKS.with(|c| c.borrow_mut().clear());
    PIXEL_BUF.with(|c| *c.borrow_mut() = Vec::new());
}

fn paint_surface(
    tree: &LayoutTree,
    dom: &Dom,
    options: &Options,
    content: &Content<'_>,
    embedded: bool,
    layer: Option<TransitionLayer<'_>>,
) -> (Pixmap, Stats) {
    let width = ((options.width as f32) * options.scale).round().max(1.0) as u32;
    let height = ((options.height as f32) * options.scale).round().max(1.0) as u32;
    let transparent = embedded || tree.needs_transparent_backdrop();
    let size = tiny_skia::IntSize::from_wh(width, height).expect("a non-empty pixmap");
    let len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .expect("pixmap byte size");
    let fill_byte = if !transparent { 255u8 } else { 0u8 };
    let mut buf = PIXEL_BUF.with(|slot| {
        let mut current = slot.borrow_mut();
        if current.capacity() >= len
            && current.capacity() <= len.saturating_mul(2).max(2 * 1024 * 1024)
        {
            std::mem::take(&mut *current)
        } else {
            Vec::new()
        }
    });
    buf.clear();
    buf.resize(len, fill_byte);
    let mut pixmap = Pixmap::from_vec(buf, size).expect("a non-empty pixmap");
    let subtree = layer.as_ref().and_then(|l| l.owner);
    let mut painter = Painter {
        layer,
        pixmap: &mut pixmap,
        tree,
        dom,
        scroll: options.scroll,
        fragment_offset: (0., 0.),
        fragments_painted: 0,
        scale: options.scale,
        clip: None,
        clip_mask: ClipMask::default(),
        canvas_source: None,
        grid_backgrounds: HashSet::new(),
        glyphs: color_glyph::OutlineCache::new(),
        font_boxes: HashMap::new(),
        replaced: content.replaced,
        vector: content.vector,
        fragment_effect: content.fragment_effect,
        background: content.background,
        controls: content.controls,
        focused: content.focused,
        highlights: content.highlights,
        stats: Stats::default(),
        layer_pixels: 0,
    };
    if let Some(owner) = subtree {
        if let Some(id) = tree.box_of(owner) {
            painter.paint_box(id);
        } else if let Some(id) = tree.inline_container(owner) {
            let fixed = tree.fixed_ancestor(id).is_some();
            let content = painter.to_output(tree.content_box(id), fixed);
            painter.inline_backgrounds(id, fixed);
            painter.paint_inline(id, content.x, content.y);
        }
    } else if let Some(root) = tree.root() {
        // A filter on the document element includes the canvas
        // background, including one propagated from body. Defer that
        // paint until the filter group exists. Keep a transformed root's
        // untransformed canvas in its own coordinate space.
        let in_group = !tree.get(root).style.get_effects().filter.0.is_empty()
            && tree.local_projection(root).is_none()
            && u64::from(width) * u64::from(height) <= 32 * 1024 * 1024;
        if !in_group {
            painter.paint_canvas(!transparent);
        }
        painter.paint_box(root);
    }
    let mut stats = painter.stats;
    stats.masks_made = painter.clip_mask.made;
    stats.mask_cuts = painter.clip_mask.cuts;
    if transparent && !embedded {
        // Blend against the page's own backdrop first. Only the final
        // root group is composited onto the white screenshot surface.
        for pixel in pixmap.data_mut().chunks_exact_mut(4) {
            let white = 255 - pixel[3];
            for c in &mut pixel[..3] {
                *c = c.saturating_add(white);
            }
            pixel[3] = 255;
        }
    }
    (pixmap, stats)
}

/// Counts of what a render did, for tests to check that work stays in
/// proportion to what shows.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(test), allow(dead_code))]
struct Stats {
    /// Glyphs and bitmaps drawn, and how many of them crossed a clip's edge.
    drawn: usize,
    masked: usize,
    /// Glyphs, bitmaps and rectangles skipped because they could not show.
    culled: usize,
    /// Clip masks allocated, and clips cut into them.
    masks_made: usize,
    mask_cuts: usize,
}

#[derive(Clone, Copy, Default)]
struct FaceInk {
    bounds: Option<[f32; 4]>,
    layered: bool,
}

struct Painter<'a> {
    layer: Option<TransitionLayer<'a>>,
    pixmap: &'a mut Pixmap,
    tree: &'a LayoutTree,
    dom: &'a Dom,
    scroll: (f32, f32),
    fragment_offset: (f32, f32),
    fragments_painted: usize,
    scale: f32,
    /// The clip in output coordinates, if any box above clips.
    clip: Option<Rect>,
    /// The mask draws under the clip go through.
    clip_mask: ClipMask,
    /// The one background already painted over the entire canvas.
    canvas_source: Option<BoxId>,
    /// Glyph outlines at a size, by font, glyph and size.
    grid_backgrounds: HashSet<BoxId>,
    glyphs: color_glyph::OutlineCache<Rc<Path>, i16>,
    /// The box around every glyph of a font, by font.
    font_boxes: HashMap<(u64, u32), FaceInk>,
    replaced: ReplacedContent<'a>,
    vector: &'a dyn Fn(NodeId) -> Option<(BackgroundImage, f32)>,
    fragment_effect: Option<FragmentEffect>,
    background: &'a dyn Fn(&str) -> Option<BackgroundImage>,
    controls: ControlFaces<'a>,
    focused: Option<NodeId>,
    highlights: &'a [TextHighlight],
    stats: Stats,
    layer_pixels: u64,
}

/// Where a draw can show.
#[derive(Clone, Copy)]
enum Reach {
    /// Nowhere: it misses the output, or the clip hides all of it.
    Nowhere,
    /// Only on pixels the clip, if there is one, leaves whole.
    Whole,
    /// Across the edge of the clip's rectangle, within the given pixels
    /// (`[left, top, right, bottom)`, on the output).
    ClipEdge(tiny_skia::Rect, [usize; 4]),
}

/// The mask that draws under a clip go through. tiny-skia takes only masks
/// the size of the pixmap, and blends through a mask with arithmetic of its
/// own (coverage scaled before blending, no shortcut for opaque colours), so
/// a draw under a clip goes through a mask even where the clip hides none
/// of it, to come out as it always has. One buffer serves every clip: it is
/// opaque everywhere, except that a draw crossing the clip's edge first
/// cuts the clip into the pixels it covers, and mends them afterwards.
#[derive(Default)]
struct ClipMask {
    mask: Option<Mask>,
    /// Buffers allocated, and cuts made into them.
    made: usize,
    cuts: usize,
}

impl ClipMask {
    /// The buffer for a `width × height` output, opaque everywhere.
    fn open(&mut self, width: u32, height: u32) -> &mut Mask {
        if self.mask.is_none() {
            self.made += 1;
        }
        self.mask.get_or_insert_with(|| {
            let size = tiny_skia::IntSize::from_wh(width, height).expect("a non-empty pixmap");
            Mask::from_vec(vec![255; width as usize * height as usize], size)
                .expect("a mask the size of the pixmap")
        })
    }

    /// The buffer with `clip` cut into `region`: cleared there, then the
    /// clip's rectangle drawn as tiny-skia draws a whole clip's mask. A
    /// pixel's coverage depends only on the edges that cross it, and where
    /// the region cuts the rectangle short, its edges lie on pixel
    /// boundaries a pixel away from anything the draw touches.
    fn cut(&mut self, clip: tiny_skia::Rect, region: [usize; 4], width: u32, height: u32) -> &Mask {
        self.cuts += 1;
        let mask = self.open(width, height);
        fill_region(mask, region, 0);
        let [left, top, right, bottom] = region.map(|v| v as f32);
        if let Some(rect) = tiny_skia::Rect::from_ltrb(
            clip.left().max(left),
            clip.top().max(top),
            clip.right().min(right),
            clip.bottom().min(bottom),
        ) {
            let path = PathBuilder::from_rect(rect);
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        }
        mask
    }

    /// Makes `region` opaque again after a cut.
    fn mend(&mut self, region: [usize; 4]) {
        if let Some(mask) = &mut self.mask {
            fill_region(mask, region, 255);
        }
    }
}

/// Sets the pixels of `region` (`[left, top, right, bottom)`) of a mask.
fn fill_region(mask: &mut Mask, [left, top, right, bottom]: [usize; 4], value: u8) {
    let stride = mask.width() as usize;
    let data = mask.data_mut();
    for row in top..bottom {
        data[row * stride + left..row * stride + right].fill(value);
    }
}

/// An sRGB colour with alpha, components in 0..=1.
#[derive(Clone, Copy, PartialEq)]
struct Rgba([f32; 4]);

impl Rgba {
    fn from_style(color: &AbsoluteColor) -> Self {
        let srgb = color.to_color_space(ColorSpace::Srgb);
        let c = srgb.raw_components();
        Rgba([c[0], c[1], c[2], c[3]])
    }

    fn is_transparent(&self) -> bool {
        self.0[3] <= 0.0
    }

    fn paint(&self) -> Paint<'static> {
        let mut paint = Paint::default();
        let [r, g, b, a] = self.0;
        paint.set_color(
            tiny_skia::Color::from_rgba(
                r.clamp(0.0, 1.0),
                g.clamp(0.0, 1.0),
                b.clamp(0.0, 1.0),
                a.clamp(0.0, 1.0),
            )
            .expect("components in range"),
        );
        paint.anti_alias = true;
        paint
    }
}

fn background_color(style: &ComputedValues) -> Rgba {
    let current = style.clone_color();
    Rgba::from_style(
        &style
            .get_background()
            .background_color
            .resolve_to_absolute(&current),
    )
}

fn text_color(style: &ComputedValues) -> Rgba {
    Rgba::from_style(&style.clone_color())
}

/// The bounds `[left, top, right, bottom]` of a rectangle placed by
/// `transform`.
fn transformed_bounds(rect: tiny_skia::Rect, transform: Transform) -> [f32; 4] {
    let t = transform;
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for (x, y) in [
        (rect.left(), rect.top()),
        (rect.right(), rect.top()),
        (rect.left(), rect.bottom()),
        (rect.right(), rect.bottom()),
    ] {
        let (px, py) = (t.sx * x + t.kx * y + t.tx, t.ky * x + t.sy * y + t.ty);
        bounds = [
            bounds[0].min(px),
            bounds[1].min(py),
            bounds[2].max(px),
            bounds[3].max(py),
        ];
    }
    bounds
}

impl Painter<'_> {
    /// Document coordinates to output coordinates.
    fn to_output(&self, rect: Rect, fixed: bool) -> Rect {
        let (sx, sy) = if fixed { (0.0, 0.0) } else { self.scroll };
        Rect::new(
            (rect.x + self.fragment_offset.0 - sx) * self.scale,
            (rect.y + self.fragment_offset.1 - sy) * self.scale,
            rect.width * self.scale,
            rect.height * self.scale,
        )
    }

    fn intersect_clip(&self, rect: Rect) -> Option<Rect> {
        let clip = match self.clip {
            None => return Some(rect),
            Some(c) => c,
        };
        let x = rect.x.max(clip.x);
        let y = rect.y.max(clip.y);
        let right = rect.right().min(clip.right());
        let bottom = rect.bottom().min(clip.bottom());
        (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
    }

    /// Whether a rectangle in output coordinates lies wholly off the
    /// output, a pixel of slack included for anti-aliasing (false for odd
    /// geometry, which is left to tiny-skia).
    fn off_output(&self, rect: Rect) -> bool {
        let (width, height) = (self.pixmap.width() as f32, self.pixmap.height() as f32);
        rect.right() < -1.0 || rect.bottom() < -1.0 || rect.x > width + 1.0 || rect.y > height + 1.0
    }

    /// Whether nothing can show through the current clip: it has no area
    /// or lies off the output.
    fn clipped_away(&self) -> bool {
        self.clip
            .is_some_and(|clip| clip.width <= 0.0 || clip.height <= 0.0 || self.off_output(clip))
    }

    /// Where a draw whose ink lies within `[left, top, right, bottom]`
    /// (output coordinates) can show. Rasterizing touches only the pixels
    /// the ink's bounds round out to, and a clip's mask is opaque on the
    /// pixels the clip covers whole and clear past those it touches; a
    /// pixel of slack on each side absorbs rounding.
    fn reach(&self, [left, top, right, bottom]: [f32; 4]) -> Reach {
        let (width, height) = (self.pixmap.width() as f32, self.pixmap.height() as f32);
        // The clip's rectangle as its mask is drawn from; without one (odd
        // geometry), the mask stays clear and hides everything.
        let clip = match self.clip {
            None => None,
            Some(clip) => match tiny_skia::Rect::from_xywh(clip.x, clip.y, clip.width, clip.height)
            {
                Some(rect) => Some(rect),
                None => return Reach::Nowhere,
            },
        };
        if ![left, top, right, bottom].iter().all(|v| v.is_finite()) {
            // Odd geometry goes through the whole clip, as it always did.
            let output = [0, 0, width as usize, height as usize];
            return clip.map_or(Reach::Whole, |clip| Reach::ClipEdge(clip, output));
        }
        let x0 = (left.floor() - 1.0).max(0.0);
        let y0 = (top.floor() - 1.0).max(0.0);
        let x1 = (right.ceil() + 1.0).min(width);
        let y1 = (bottom.ceil() + 1.0).min(height);
        if x0 >= x1 || y0 >= y1 {
            return Reach::Nowhere;
        }
        let Some(clip) = clip else {
            return Reach::Whole;
        };
        if clip.width() <= 0.0
            || clip.height() <= 0.0
            || x1 <= clip.left().floor() - 1.0
            || y1 <= clip.top().floor() - 1.0
            || x0 >= clip.right().ceil() + 1.0
            || y0 >= clip.bottom().ceil() + 1.0
        {
            return Reach::Nowhere;
        }
        if x0 >= clip.left().ceil() + 1.0
            && y0 >= clip.top().ceil() + 1.0
            && x1 <= clip.right().floor() - 1.0
            && y1 <= clip.bottom().floor() - 1.0
        {
            return Reach::Whole;
        }
        Reach::ClipEdge(clip, [x0, y0, x1, y1].map(|v| v as usize))
    }

    /// Runs `draw` for ink within `bounds` (output coordinates), under the
    /// clip: not at all where it cannot show, and with the clip cut into
    /// the mask only when it crosses the clip's edge.
    fn draw_clipped(&mut self, bounds: [f32; 4], draw: impl FnOnce(&mut Pixmap, Option<&Mask>)) {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        match self.reach(bounds) {
            Reach::Nowhere => self.stats.culled += 1,
            Reach::Whole => {
                self.stats.drawn += 1;
                if self.clip.is_some() {
                    let mask = self.clip_mask.open(width, height);
                    draw(self.pixmap, Some(mask));
                } else {
                    draw(self.pixmap, None);
                }
            }
            Reach::ClipEdge(clip, region) => {
                self.stats.drawn += 1;
                self.stats.masked += 1;
                let mask = self.clip_mask.cut(clip, region, width, height);
                draw(self.pixmap, Some(mask));
                self.clip_mask.mend(region);
            }
        }
    }

    fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        if color.is_transparent() {
            return;
        }
        let Some(rect) = self.intersect_clip(rect) else {
            return;
        };
        if self.off_output(rect) {
            self.stats.culled += 1;
            return;
        }
        let Some(rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height) else {
            return;
        };
        if color.0[3] >= 1.0
            && rect.left().fract() == 0.0
            && rect.top().fract() == 0.0
            && rect.right().fract() == 0.0
            && rect.bottom().fract() == 0.0
        {
            let w = self.pixmap.width() as i32;
            let h = self.pixmap.height() as i32;
            let x0 = (rect.left() as i32).clamp(0, w) as usize;
            let y0 = (rect.top() as i32).clamp(0, h) as usize;
            let x1 = (rect.right() as i32).clamp(0, w) as usize;
            let y1 = (rect.bottom() as i32).clamp(0, h) as usize;
            if x0 < x1 && y0 < y1 {
                let c = tiny_skia::Color::from_rgba(
                    color.0[0].clamp(0.0, 1.0),
                    color.0[1].clamp(0.0, 1.0),
                    color.0[2].clamp(0.0, 1.0),
                    1.0,
                )
                .expect("components in range")
                .to_color_u8();
                let px = tiny_skia::PremultipliedColorU8::from_rgba(
                    c.red(),
                    c.green(),
                    c.blue(),
                    255,
                )
                .expect("opaque pixel");
                let stride = self.pixmap.width() as usize;
                let pixels = self.pixmap.pixels_mut();
                for y in y0..y1 {
                    let row = y * stride;
                    pixels[row + x0..row + x1].fill(px);
                }
            }
            return;
        }
        self.pixmap
            .fill_rect(rect, &color.paint(), Transform::identity(), None);
    }

    /// Propagate the complete background to the canvas. The painting
    /// area covers the canvas, but sizing and offsets use the root box.
    fn paint_canvas(&mut self, already_white: bool) {
        use style::values::computed::image::Image;
        let Some(root) = self.tree.root() else {
            return;
        };
        let root_box = self.tree.get(root);
        let mut owner = root;
        if background_color(&root_box.style).is_transparent()
            && root_box
                .style
                .get_background()
                .background_image
                .0
                .iter()
                .all(|im| matches!(im, Image::None))
            && root_box.style.clone_contain().is_empty()
            && let Some(html) = root_box.node
            && self.dom.is_html_element(html, "html")
            && let Some(body) = self
                .dom
                .child_elements(html)
                .find(|&n| self.dom.is_html_element(n, "body"))
            && let Some(id) = self.tree.box_of(body)
            && self.tree.get(id).style.clone_contain().is_empty()
        {
            owner = id;
        }
        self.canvas_source = Some(owner);
        let style = &self.tree.get(owner).style;
        let area = Rect::new(
            0.,
            0.,
            self.pixmap.width() as f32,
            self.pixmap.height() as f32,
        );
        let color = background_color(style);
        if !color.is_transparent()
            && !(already_white
                && color.0[0] >= 1.0
                && color.0[1] >= 1.0
                && color.0[2] >= 1.0
                && color.0[3] >= 1.0)
        {
            self.fill_rect(area, color);
        }
        if style
            .get_background()
            .background_image
            .0
            .iter()
            .any(|im| !matches!(im, Image::None))
        {
            let position = |rect| backgrounds::snap(self.to_output(rect, false));
            self.canvas_layers(
                style,
                position(self.tree.border_box(root)),
                position(self.tree.padding_box(root)),
                position(self.tree.content_box(root)),
                area,
            );
        }
    }

    /// Inline participants can share a line with unrelated text. Filter
    /// both their glyphs and their backgrounds by the nearest capture.
    fn other_inline_layer(&self, owner: BoxId, node: NodeId) -> bool {
        let Some(layer) = &self.layer else {
            return false;
        };
        let root = self.tree.element_of(owner);
        for element in std::iter::once(node).chain(self.dom.ancestors(node)) {
            if Some(element) == root {
                break;
            }
            if layer.named.contains(&element) {
                return layer.owner != Some(element);
            }
        }
        layer.owner.is_some_and(|el| self.tree.box_of(el).is_none())
    }

    fn captured_separately(&self, id: BoxId) -> bool {
        let Some(layer) = &self.layer else {
            return false;
        };
        self.tree
            .get(id)
            .node
            .is_some_and(|node| Some(node) != layer.owner && layer.named.contains(&node))
    }

    // An empty flow box paints inside its own decoration bounds. Keep
    // source-over grouping intact without clearing a viewport-sized
    // layer for every translucent tile or empty grid cell.
    fn paint_opacity_leaf(&mut self, id: BoxId, alpha: f32, blend: tiny_skia::BlendMode) -> bool {
        let tree = self.tree;
        let b = tree.get(id);
        if b.kind != BoxKind::Block
            || b.node.is_none()
            || self.focused == b.node
            || !tree.children(id).is_empty()
            || !tree.columns(id).is_empty()
            || !tree.table_edges(id).is_empty()
            || !b.style.get_effects().box_shadow.0.is_empty()
            || tree.outside_marker(id).is_some()
            || !tree.paint_order(id).is_empty()
            || self.layer.is_some()
            || !matches!(
                b.style.clone_display().inside(),
                style::values::specified::box_::DisplayInside::Flow
                    | style::values::specified::box_::DisplayInside::FlowRoot
            )
        {
            return false;
        }
        let fixed = tree.fixed_ancestor(id).is_some();
        let rect = self.to_output(tree.border_box(id), fixed);
        let x = (rect.x.floor() - 1.).max(0.) as u32;
        let y = (rect.y.floor() - 1.).max(0.) as u32;
        let right = ((rect.right().ceil() + 1.).max(0.) as u32).min(self.pixmap.width());
        let bottom = ((rect.bottom().ceil() + 1.).max(0.) as u32).min(self.pixmap.height());
        if x >= right || y >= bottom {
            self.stats.culled += 1;
            return true;
        }
        let pixels = u64::from(right - x) * u64::from(bottom - y);
        if self.layer_pixels + pixels > 32 * 1024 * 1024 {
            return false;
        }
        let Some(mut layer) = Pixmap::new(right - x, bottom - y) else {
            return false;
        };
        let clip = self.clip.take();
        let outer_mask = std::mem::take(&mut self.clip_mask);
        let offset = self.fragment_offset;
        self.fragment_offset = (
            offset.0 - x as f32 / self.scale,
            offset.1 - y as f32 / self.scale,
        );
        std::mem::swap(&mut layer, self.pixmap);
        if !self.grid_backgrounds.remove(&id) {
            self.paint_decoration(id);
        }
        std::mem::swap(&mut layer, self.pixmap);
        self.clip = clip;
        self.clip_mask = outer_mask;
        self.fragment_offset = offset;
        let paint = tiny_skia::PixmapPaint {
            opacity: alpha,
            blend_mode: blend,
            ..Default::default()
        };
        self.draw_clipped(
            [x as f32, y as f32, right as f32, bottom as f32],
            |canvas, mask| {
                canvas.draw_pixmap(
                    x as i32,
                    y as i32,
                    layer.as_ref(),
                    &paint,
                    Transform::identity(),
                    mask,
                );
            },
        );
        true
    }

    /// Copy the already composited backdrop once, filter its transformed
    /// border area, and return it to local coordinates. The element's own
    /// decorations and children paint above it before the final group blend.
    fn paint_backdrop(&self, id: BoxId, layer: &mut Pixmap, transform: Transform) {
        let Some(inverse) = transform.invert() else {
            return;
        };
        let b = self.tree.get(id);
        if b.style.get_inherited_box().visibility != style::computed_values::visibility::T::Visible
        {
            return;
        }
        let rect = backgrounds::snap(self.to_output(
            self.tree.border_box(id),
            self.tree.fixed_ancestor(id).is_some(),
        ));
        let Some(bounds) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
        else {
            return;
        };
        let shape = self
            .rounded_box(id)
            .unwrap_or_else(|| PathBuilder::from_rect(bounds));
        let Some(transformed) = shape.clone().transform(transform) else {
            return;
        };
        let bounds = transformed.bounds();
        let left = bounds.left().floor().max(0.) as i32;
        let top = bounds.top().floor().max(0.) as i32;
        let right = bounds.right().ceil().min(layer.width() as f32) as i32;
        let bottom = bounds.bottom().ceil().min(layer.height() as f32) as i32;
        if right <= left || bottom <= top {
            return;
        }
        let Some(mut sample) = Pixmap::new((right - left) as u32, (bottom - top) as u32) else {
            return;
        };
        sample.draw_pixmap(
            -left,
            -top,
            self.pixmap.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
        let local = Rect::new(0., 0., sample.width() as f32, sample.height() as f32);
        self.filter_pixels(
            &mut sample,
            &b.style.get_effects().backdrop_filter.0,
            local,
            true,
        );
        let Some(mut clip) = Mask::new(layer.width(), layer.height()) else {
            return;
        };
        clip.fill_path(&shape, FillRule::Winding, true, Transform::identity());
        let paint = tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        };
        layer.draw_pixmap(left, top, sample.as_ref(), &paint, inverse, Some(&clip));
    }

    fn paint_box(&mut self, id: BoxId) {
        let tree = self.tree;
        if tree.anchor_hidden(id) || self.captured_separately(id) {
            return;
        }
        let b = tree.get(id);
        let alpha = if b.node.is_some() || tree.is_backdrop(id) {
            b.style.clone_opacity().clamp(0., 1.)
        } else {
            1.
        };
        if alpha == 0. {
            return;
        }
        use style::computed_values::{isolation::T as Isolation, mix_blend_mode::T as Mix};
        use tiny_skia::BlendMode;
        let blend = match b.style.clone_mix_blend_mode() {
            Mix::Normal => BlendMode::SourceOver,
            Mix::Multiply => BlendMode::Multiply,
            Mix::Screen => BlendMode::Screen,
            Mix::Overlay => BlendMode::Overlay,
            Mix::Darken => BlendMode::Darken,
            Mix::Lighten => BlendMode::Lighten,
            Mix::ColorDodge => BlendMode::ColorDodge,
            Mix::ColorBurn => BlendMode::ColorBurn,
            Mix::HardLight => BlendMode::HardLight,
            Mix::SoftLight => BlendMode::SoftLight,
            Mix::Difference => BlendMode::Difference,
            Mix::Exclusion => BlendMode::Exclusion,
            Mix::Hue => BlendMode::Hue,
            Mix::Saturation => BlendMode::Saturation,
            Mix::Color => BlendMode::Color,
            Mix::Luminosity => BlendMode::Luminosity,
            Mix::PlusLighter => BlendMode::Plus,
        };
        let isolate = blend != BlendMode::SourceOver
            || b.style.clone_isolation() == Isolation::Isolate
            || b.style
                .get_box()
                .will_change
                .bits
                .contains(style::values::specified::box_::WillChangeBits::BACKDROP_ROOT);
        let backdrop = tree.root() != Some(id)
            && b.node.is_some()
            && !b.style.get_effects().backdrop_filter.0.is_empty();
        let filtered = b.node.is_some() && !b.style.get_effects().filter.0.is_empty();
        let masked = b.node.is_some()
            && b.style
                .get_svg()
                .mask_image
                .0
                .iter()
                .any(|image| !matches!(image, style::values::computed::image::Image::None));
        let clip_fragment = if let style::values::computed::basic_shape::ClipPath::Url(url) =
            &b.style.get_svg().clip_path
        {
            url.resource_reference()
                .and_then(|u| self.svg_effect(u, "clipPath"))
        } else {
            None
        };
        let legacy = tree
            .legacy_clip(id)
            .map(|rect| self.to_output(rect, tree.fixed_ancestor(id).is_some()));
        if legacy.is_some_and(|rect| rect.width <= 0. || rect.height <= 0.) {
            return;
        }
        let projection = tree.local_projection(id);
        if projection.is_some_and(|p| p.hidden) && !tree.separate_backface_children(id) {
            return;
        }
        let matrix = projection.and_then(|p| p.affine());
        let projective = projection.filter(|_| matrix.is_none());
        let shape = self.css_clip(id).or_else(|| {
            let bx = b.style.get_box();
            if b.kind == BoxKind::Replaced
                || bx.overflow_x != Overflow::Visible
                || bx.overflow_y != Overflow::Visible
            {
                self.rounded_box(id)
                    .map(|path| (Some(path), FillRule::Winding))
            } else {
                None
            }
        });
        if matches!(shape, Some((None, _))) {
            return;
        }
        if shape.is_none()
            && projection.is_none()
            && alpha == 1.
            && !filtered
            && !backdrop
            && !isolate
            && !masked
            && clip_fragment.is_none()
            && legacy.is_none()
        {
            return self.paint_subtree(id);
        }
        if (alpha < 1. || isolate)
            && shape.is_none()
            && projection.is_none()
            && !filtered
            && !backdrop
            && !masked
            && clip_fragment.is_none()
            && legacy.is_none()
            && self.paint_opacity_leaf(id, alpha, blend)
        {
            return;
        }
        let mut transform = Transform::identity();
        if let Some(m) = matrix {
            let (x, y) = if tree.fixed_ancestor(id).is_none() {
                self.scroll
            } else {
                (0., 0.)
            };
            transform = Transform::from_row(
                m.m11,
                m.m12,
                m.m21,
                m.m22,
                (m.m31 + m.m11 * x + m.m21 * y - x) * self.scale,
                (m.m32 + m.m12 * x + m.m22 * y - y) * self.scale,
            );
            if transform.invert().is_none() {
                return;
            }
            if shape.is_none()
                && alpha == 1.
                && !filtered
                && !backdrop
                && !isolate
                && !masked
                && clip_fragment.is_none()
                && legacy.is_none()
                && transform.is_translate()
                && tree.fixed_ancestor(id).is_none()
            {
                let saved = self.scroll;
                self.scroll = (
                    saved.0 - transform.tx / self.scale,
                    saved.1 - transform.ty / self.scale,
                );
                self.paint_subtree(id);
                self.scroll = saved;
                return;
            }
        }
        // Opacity applies to the whole stacking context. Composite a
        // transparent layer once so overlapping children do not double-blend.
        let (w, h) = (self.pixmap.width(), self.pixmap.height());
        let pixels = u64::from(w) * u64::from(h);
        if self.layer_pixels
            + pixels
                * if projective.is_some() || backdrop {
                    2
                } else {
                    1
                }
            > 32 * 1024 * 1024
        {
            return self.paint_subtree(id);
        }
        let Some(mut layer) = Pixmap::new(w, h) else {
            return;
        };
        if backdrop && projective.is_none() {
            self.paint_backdrop(id, &mut layer, transform);
        }
        let clip = self.clip.take();
        self.layer_pixels += pixels;
        std::mem::swap(&mut layer, self.pixmap);
        if filtered
            && tree.root() == Some(id)
            && self.canvas_source.is_none()
            && self
                .layer
                .as_ref()
                .is_none_or(|layer| layer.owner.is_none())
        {
            self.paint_canvas(false);
        }
        self.paint_subtree(id);
        std::mem::swap(&mut layer, self.pixmap);
        self.layer_pixels -= pixels;
        let border = backgrounds::snap(
            self.to_output(tree.border_box(id), tree.fixed_ancestor(id).is_some()),
        );
        if filtered {
            self.filter_pixels(&mut layer, &b.style.get_effects().filter.0, border, false);
        }
        if let Some(effect) = clip_fragment {
            self.clip_fragment(&mut layer, border, &effect);
        }
        if masked {
            self.apply_masks(id, &mut layer);
        }
        if let Some(rect) = legacy {
            let Some(rect) = tiny_skia::Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
            else {
                self.clip = clip;
                return;
            };
            let path = PathBuilder::from_rect(rect);
            if let Some(mut mask) = Mask::new(w, h) {
                mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
                layer.apply_mask(&mask);
            }
        }
        self.clip = clip;
        let shape = if let Some(plane) = projective {
            // Clip the unprojected layer in its own local coordinates.
            if let Some((Some(path), rule)) = shape {
                let Some(mut mask) = Mask::new(w, h) else {
                    return;
                };
                mask.fill_path(&path, rule, true, Transform::identity());
                layer.apply_mask(&mask);
            }
            let Some(projected) =
                self.project_layer(&layer, plane, tree.fixed_ancestor(id).is_some())
            else {
                return;
            };
            layer = projected;
            None
        } else {
            shape
        };
        let mut mask = self.clip.and_then(|r| {
            let mut mask = Mask::new(w, h)?;
            if let Some(rect) = tiny_skia::Rect::from_xywh(r.x, r.y, r.width, r.height) {
                mask.fill_path(
                    &PathBuilder::from_rect(rect),
                    FillRule::Winding,
                    true,
                    Transform::identity(),
                );
            }
            Some(mask)
        });
        if let Some((Some(path), rule)) = shape {
            if let Some(existing) = mask.as_mut() {
                existing.intersect_path(&path, rule, true, transform);
            } else if let Some(mut local) = Mask::new(w, h) {
                local.fill_path(&path, rule, true, transform);
                mask = Some(local);
            }
        }
        let paint = tiny_skia::PixmapPaint {
            opacity: alpha,
            blend_mode: blend,
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        };
        self.pixmap
            .draw_pixmap(0, 0, layer.as_ref(), &paint, transform, mask.as_ref());
    }

    fn paint_decoration(&mut self, id: BoxId) {
        if self.captured_separately(id) {
            return;
        }
        let tree = self.tree;
        let b = tree.get(id);
        let style: &ComputedValues = &b.style;
        let visible =
            style.get_inherited_box().visibility == style::computed_values::visibility::T::Visible;
        let fixed = tree.fixed_ancestor(id).is_some();
        let border_box = backgrounds::snap(self.to_output(tree.border_box(id), fixed));
        let padding_box = backgrounds::snap(self.to_output(tree.padding_box(id), fixed));
        if visible && b.node.is_some() {
            self.box_shadows(style, border_box, padding_box, false);
        }
        // Backgrounds and borders stay within the border box.
        if visible && !self.off_output(border_box) {
            let propagated = self.canvas_source == Some(id);
            let overflow = style.get_box();
            let corners = if b.kind != BoxKind::Replaced
                && overflow.overflow_x == Overflow::Visible
                && overflow.overflow_y == Overflow::Visible
            {
                self.rounded_box(id)
            } else {
                None
            };
            let content = backgrounds::snap(self.to_output(tree.content_box(id), fixed));
            use style::computed_values::background_attachment::single_value::T as Attachment;
            let bg = style.get_background();
            let scroll = if bg
                .background_attachment
                .0
                .iter()
                .any(|a| *a == Attachment::Local)
                && tree.is_scroll_container(id)
            {
                Some(backgrounds::snap(
                    self.to_output(tree.local_background_area(id), fixed),
                ))
            } else {
                None
            };
            self.with_corner_clip(corners, |painter| {
                if !propagated {
                    use style::values::specified::background::BackgroundClip;
                    let area = match bg.background_clip.0.get(
                        (bg.background_image.0.len().max(1) - 1)
                            % bg.background_clip.0.len().max(1),
                    ) {
                        Some(BackgroundClip::PaddingBox) => padding_box,
                        Some(BackgroundClip::ContentBox) => content,
                        _ => border_box,
                    };
                    let last = bg.background_image.0.len().saturating_sub(1);
                    let area = if let Some(scroll) = scroll
                        && bg
                            .background_attachment
                            .0
                            .get(last % bg.background_attachment.0.len().max(1))
                            == Some(&Attachment::Local)
                    {
                        backgrounds::local_rect(area, padding_box, scroll, true)
                    } else {
                        area
                    };
                    painter.fill_rect(area, background_color(style));
                }
                if b.node.is_some() || tree.is_backdrop(id) {
                    if !propagated {
                        painter.background_layers(
                            id,
                            style,
                            border_box,
                            padding_box,
                            content,
                            scroll,
                        );
                    }
                    painter.box_shadows(style, border_box, padding_box, true);
                }
                if !tree.has_collapsed_border(id) {
                    painter.paint_borders(id, border_box, padding_box, style);
                }
            });
        }
    }

    fn paint_table_base(&mut self, id: BoxId, fixed: bool) {
        let tree = self.tree;
        // The table, column, row and cell backgrounds come first. A
        // foreground child can then paint over the shared grid lines.
        let mut todo: Vec<_> = tree.children(id).iter().rev().copied().collect();
        while let Some(child) = todo.pop() {
            if !self.table_background(child) {
                continue;
            }
            self.paint_decoration(child);
            self.grid_backgrounds.insert(child);
            if !tree.clips_overflow(child) {
                todo.extend(tree.children(child).iter().rev().copied());
            }
        }
        // Paint grid winners once, over both cell and column backgrounds.
        // A shared edge may extend beyond either participating cell.
        for edge in tree.table_edges(id) {
            let source = &tree.get(edge.source).style;
            if source.get_inherited_box().visibility
                != style::computed_values::visibility::T::Visible
            {
                continue;
            }
            let b = source.get_border();
            let color = [
                &b.border_top_color,
                &b.border_right_color,
                &b.border_bottom_color,
                &b.border_left_color,
            ][edge.side];
            let color = Rgba::from_style(&color.resolve_to_absolute(&source.clone_color()));
            let table = tree.border_box(id);
            let mut rect = edge.rect;
            rect.x += table.x;
            rect.y += table.y;
            self.fill_rect(backgrounds::snap(self.to_output(rect, fixed)), color);
        }
    }

    fn table_background(&self, id: BoxId) -> bool {
        // Keep effects and transforms in their own paint layers.
        let b = self.tree.get(id);
        use catpaw_layout::Positioning;
        use style::values::specified::box_::{DisplayInside, DisplayOutside};
        let display = b.style.clone_display();
        let in_flow_block = display.outside() == DisplayOutside::Block
            && display.inside() == DisplayInside::Flow
            && b.positioning == Positioning::Static
            && !b.style.get_box().float.is_floating();
        (self.tree.has_collapsed_border(id) || in_flow_block)
            && !matches!(b.positioning, Positioning::Absolute | Positioning::Fixed)
            && !self.tree.is_collapsed_table(id)
            && b.style.clone_opacity() == 1.
            && b.style.get_effects().filter.0.is_empty()
            && self.tree.local_projection(id).is_none()
    }

    fn paint_subtree(&mut self, id: BoxId) {
        let tree = self.tree;
        let b = tree.get(id);
        let style: &ComputedValues = &b.style;
        let hidden_face = tree.separate_backface_children(id)
            && tree.local_projection(id).is_some_and(|p| p.hidden);
        let visible = !hidden_face
            && style.get_inherited_box().visibility
                == style::computed_values::visibility::T::Visible;
        let fixed = tree.fixed_ancestor(id).is_some();
        let border_box = backgrounds::snap(self.to_output(tree.border_box(id), fixed));
        let padding_box = backgrounds::snap(self.to_output(tree.padding_box(id), fixed));
        if !self.grid_backgrounds.remove(&id) && !hidden_face {
            self.paint_decoration(id);
        }
        if !tree.table_edges(id).is_empty() {
            self.paint_table_base(id, fixed);
        }
        if style.clone_content_visibility() == style::values::computed::ContentVisibility::Hidden {
            return;
        }
        let (clip_x, clip_y) = tree.clip_axes(id);
        let outer_clip = self.clip;
        if clip_x || clip_y {
            let mut clip = padding_box;
            if !clip_x {
                clip.x = 0.;
                clip.width = self.pixmap.width() as f32;
            }
            if !clip_y {
                clip.y = 0.;
                clip.height = self.pixmap.height() as f32;
            }
            self.clip = self.intersect_clip(clip).or(Some(Rect::default()));
        }
        if !self.clipped_away() {
            if tree.columns(id).is_empty() {
                self.paint_contents(id, fixed, visible, padding_box);
            } else {
                self.paint_columns(id, fixed, visible, padding_box);
            }
        }
        self.clip = outer_clip;
        // The rendered legend straddles the fieldset border. Its own
        // overflow applies, independently of the fieldset contents.
        if let Some(legend) = tree.rendered_legend(id) {
            self.paint_box(legend);
        }
        // A focused field, list or chooser shows a ring around it.
        if visible
            && let Some(node) = b.node
            && self.focused == Some(node)
            && self.shows_focus_ring(node)
        {
            self.paint_focus_ring(border_box);
        }
    }

    fn paint_columns(&mut self, id: BoxId, fixed: bool, visible: bool, padding_box: Rect) {
        let tree = self.tree;
        let origin = tree.content_box(id);
        let columns = tree.columns(id);
        let offset = self.fragment_offset;
        let clip = self.clip;
        if visible {
            self.paint_gap_rules(id, fixed);
        }
        for column in columns {
            self.fragment_offset = offset;
            self.clip = clip;
            let bounds = column.destination.translate(origin.x, origin.y);
            let mut bounds = backgrounds::snap(self.to_output(bounds, fixed));
            // Cut between successive parts of the continuous flow. The
            // inline edge of a column is not an overflow clip.
            if column.vertical {
                bounds.y = 0.;
                bounds.height = self.pixmap.height() as f32;
            } else {
                bounds.x = 0.;
                bounds.width = self.pixmap.width() as f32;
            }
            if self.off_output(bounds) {
                continue;
            }
            let Some(clipped) = self.intersect_clip(bounds) else {
                continue;
            };
            // Bound work for deeply nested fragmentation contexts.
            if self.fragments_painted >= 16384 {
                break;
            }
            self.fragments_painted += 1;
            self.clip = Some(clipped);
            self.fragment_offset = (offset.0 + column.dx, offset.1 + column.dy);
            self.paint_contents(id, fixed, visible, padding_box);
        }
        self.clip = clip;
        self.fragment_offset = offset;
        // A positioned child whose containing block is the multicol box
        // itself belongs to that box rather than any individual column.
        for child in tree.paint_order(id) {
            if tree.positioned_in_columns(id, child) {
                self.paint_box(child);
            }
        }
    }

    fn paint_contents(&mut self, id: BoxId, fixed: bool, visible: bool, padding_box: Rect) {
        let tree = self.tree;
        let b = tree.get(id);
        let style = &*b.style;
        if visible && tree.columns(id).is_empty() {
            self.paint_gap_rules(id, fixed);
        }
        if visible && let Some(marker) = tree.outside_marker(id) {
            let content = self.to_output(tree.content_box(id), fixed);
            let origin = if style.clone_direction() == style::computed_values::direction::T::Rtl {
                content.right()
            } else {
                content.x - marker.full_width() * self.scale
            };
            let baseline = tree
                .inline_layout(id)
                .and_then(|l| l.lines().next())
                .map(|l| l.metrics().baseline);
            let marker_baseline = marker.lines().next().map_or(0., |l| l.metrics().baseline);
            let y =
                content.y + (baseline.unwrap_or(marker_baseline) - marker_baseline) * self.scale;
            self.paint_layout(&marker, origin, y, text_color(style));
        }
        if visible && b.kind == BoxKind::InlineRoot {
            let content = self.to_output(tree.content_box(id), fixed);
            self.inline_backgrounds(id, fixed);
            self.paint_inline(id, content.x, content.y);
        }
        if visible
            && b.kind == BoxKind::Replaced
            && let Some(node) = b.node
        {
            let content = self.to_output(tree.content_box(id), fixed);
            // The bitmap comes as a copy: only asked for when it can
            // show.
            let bounds = [
                padding_box.x,
                padding_box.y,
                padding_box.right(),
                padding_box.bottom(),
            ];
            if matches!(self.reach(bounds), Reach::Nowhere) {
                self.stats.culled += 1;
            } else if let Some((svg, density)) = (self.vector)(node) {
                self.paint_vector(svg, density, style, content);
            } else if let Some(bitmap) = (self.replaced)(node) {
                self.paint_replaced(&bitmap, style, content);
            } else if let Some(face) = (self.controls)(node) {
                let focused = self.focused == Some(node);
                self.paint_control(id, &face, content, padding_box, focused);
            }
        }
        for child in tree.paint_order(id) {
            if tree.rendered_legend(id) != Some(child)
                && (tree.columns(id).is_empty() || !tree.positioned_in_columns(id, child))
            {
                self.paint_box(child);
            }
        }
    }

    /// Whether focus on `node` shows a ring: text fields, lists and other
    /// controls that take typing, as browsers ring them even after a click.
    fn shows_focus_ring(&self, node: NodeId) -> bool {
        let dom = self.dom;
        if dom.is_html_element(node, "textarea") || dom.is_html_element(node, "select") {
            return true;
        }
        if !dom.is_html_element(node, "input") {
            return false;
        }
        let kind = dom
            .attr(node, "type")
            .map(|t| t.trim().to_ascii_lowercase())
            .unwrap_or_default();
        !matches!(
            kind.as_str(),
            "submit" | "reset" | "button" | "image" | "checkbox" | "radio" | "hidden"
        )
    }

    /// Draws a bitmap scaled into `rect`, clipped like everything else.
    fn paint_bitmap(&mut self, bitmap: &Pixmap, rect: Rect, quality: tiny_skia::FilterQuality) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let transform = Transform::from_translate(rect.x, rect.y).pre_scale(
            rect.width / bitmap.width() as f32,
            rect.height / bitmap.height() as f32,
        );
        let bounds = [rect.x, rect.y, rect.right(), rect.bottom()];
        self.draw_clipped(bounds, |pixmap, mask| {
            pixmap.draw_pixmap(
                0,
                0,
                bitmap.as_ref(),
                &tiny_skia::PixmapPaint {
                    quality,
                    ..Default::default()
                },
                transform,
                mask,
            );
        });
    }

    fn paint_borders(&mut self, id: BoxId, outer: Rect, inner: Rect, style: &ComputedValues) {
        use style::values::computed::BorderStyle;
        let border = style.get_border();
        let current = style.clone_color();
        let _ = id;
        let sides = [
            (
                border.border_top_style,
                &border.border_top_color,
                Rect::new(outer.x, outer.y, outer.width, inner.y - outer.y),
            ),
            (
                border.border_right_style,
                &border.border_right_color,
                Rect::new(
                    inner.right(),
                    outer.y,
                    outer.right() - inner.right(),
                    outer.height,
                ),
            ),
            (
                border.border_bottom_style,
                &border.border_bottom_color,
                Rect::new(
                    outer.x,
                    inner.bottom(),
                    outer.width,
                    outer.bottom() - inner.bottom(),
                ),
            ),
            (
                border.border_left_style,
                &border.border_left_color,
                Rect::new(outer.x, outer.y, inner.x - outer.x, outer.height),
            ),
        ];
        // A uniform rounded border is a ring. The outer corner mask is
        // applied by the stacking context or the decoration layer.
        if let Some(radii) = self.corners(style, outer)
            && sides
                .iter()
                .all(|(kind, color, _)| *kind == BorderStyle::Solid && *color == sides[0].1)
            && inner.width > 0.
            && inner.height > 0.
        {
            let (l, t, r, b) = (
                inner.x - outer.x,
                inner.y - outer.y,
                outer.right() - inner.right(),
                outer.bottom() - inner.bottom(),
            );
            let color = Rgba::from_style(&sides[0].1.resolve_to_absolute(&current));
            let mut ring = canvas::Path2d::default();
            ring.rect(outer.x, outer.y, outer.width, outer.height);
            let shapes = contour::shapes(style);
            let mut adjusted = radii;
            for (corner, (x, y)) in adjusted.iter_mut().zip([(l, t), (r, t), (r, b), (l, b)]) {
                *corner = ((corner.0 - x).max(0.), (corner.1 - y).max(0.));
            }
            if shapes == [1.; 4] && contour::fits(outer, radii) && contour::fits(inner, adjusted) {
                ring.round_rect(inner.x, inner.y, inner.width, inner.height, adjusted);
            } else {
                contour::append(&mut ring, outer, inner, radii, shapes);
            }
            if let Some(path) = ring.finish() {
                self.draw_clipped(
                    [outer.x, outer.y, outer.right(), outer.bottom()],
                    |pixmap, mask| {
                        pixmap.fill_path(
                            &path,
                            &color.paint(),
                            FillRule::EvenOdd,
                            Transform::identity(),
                            mask,
                        )
                    },
                );
                return;
            }
        }
        for (index, (side_style, color, rect)) in sides.into_iter().enumerate() {
            if matches!(side_style, BorderStyle::None | BorderStyle::Hidden)
                || rect.width <= 0.0
                || rect.height <= 0.0
            {
                continue;
            }
            let color = Rgba::from_style(&color.resolve_to_absolute(&current));
            if matches!(
                side_style,
                BorderStyle::Double | BorderStyle::Dotted | BorderStyle::Dashed
            ) {
                self.draw_rule(rect, index % 2 == 1, side_style, color);
            } else {
                self.fill_rect(rect, color);
            }
        }
    }

    fn paint_inline(&mut self, id: BoxId, origin_x: f32, origin_y: f32) {
        let tree = self.tree;
        let Some(layout) = tree.inline_layout(id) else {
            return;
        };
        let root_style: &ComputedValues = &tree.get(id).style;
        let mode = root_style.writing_mode;
        let vertical = mode.is_vertical();
        let track = if vertical {
            tree.content_box(id).width
        } else {
            0.
        };
        let scale = self.scale;
        let highlights = self.highlights;
        // Paint backgrounds in priority order under all ink on this line.
        let origin = tree.content_box(id);
        for mark in highlights.iter().filter(|h| h.owner == id) {
            let r = mark.rect;
            let area = Rect::new(
                origin_x + (r.x - origin.x) * scale,
                origin_y + (r.y - origin.y) * scale,
                r.width * scale,
                r.height * scale,
            );
            if !mark.background.is_transparent() {
                self.fill_rect(backgrounds::snap(area), mark.background);
            }
        }
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let font = run.run().font();
                let size = run.run().font_size();
                let metrics = run.run().metrics();
                let node = LayoutTree::node_of_brush(run.style().brush);
                if self.other_inline_layer(id, node) {
                    continue;
                }
                let (dx, dy) = tree.inline_offset(
                    self.dom,
                    id,
                    node,
                    line.metrics(),
                    metrics.ascent,
                    metrics.descent,
                );
                let origin_x = origin_x + dx * scale;
                let origin_y = origin_y + dy * scale;
                let face = self.font_box(font);
                let glyphs_show = vertical
                    || match self.run_ink(
                        face.bounds,
                        size,
                        run.positioned_glyphs(),
                        origin_x,
                        origin_y,
                    ) {
                        Some(ink) => !matches!(self.reach(ink), Reach::Nowhere),
                        None => true,
                    };
                let style = tree
                    .generated_style(run.style().brush, run.style().source_tag)
                    .or_else(|| tree.glyph_style(run.style().brush))
                    .map_or(root_style, |s| &**s);
                let decorations = if !highlights.is_empty()
                    || style.flags.contains(
                        style::computed_value_flags::ComputedValueFlags::HAS_TEXT_DECORATION_LINES,
                    ) {
                    self.text_decorations(
                        id,
                        &run,
                        line.metrics(),
                        (origin_x - dx * scale, origin_y - dy * scale),
                    )
                } else {
                    Vec::new()
                };
                if !glyphs_show && decorations.is_empty() {
                    self.stats.culled += 1;
                    continue;
                }
                if style.get_inherited_box().visibility
                    != style::computed_values::visibility::T::Visible
                {
                    continue;
                }
                self.annotations(id, style, &run, line.metrics(), (origin_x, origin_y));
                let color = text_color(style);
                self.draw_text_lines(&decorations, &run, (origin_x, origin_y), false);
                if glyphs_show
                    && (face.layered || !color.is_transparent() || !highlights.is_empty())
                {
                    let colors = if face.layered {
                        color_glyph::ColorLayers::new(font, Some((style, tree)))
                    } else {
                        None
                    };
                    let coords = run.run().normalized_coords();
                    let paint = color.paint();
                    let use_mask_cache = !vertical
                        && !face.layered
                        && coords.is_empty()
                        && size * scale > 0.0
                        && size * scale <= 96.0;
                    for glyph in run.positioned_glyphs() {
                        if use_mask_cache {
                            let tx = origin_x + glyph.x * scale;
                            let ty = (origin_y + (glyph.y - metrics.ascent) * scale).round()
                                + metrics.ascent * scale;
                            let mut ix = tx.floor() as i32;
                            let mut sub_x = ((tx - ix as f32) * 4.0).round() as u8;
                            if sub_x >= 4 {
                                sub_x = 0;
                                ix += 1;
                            }
                            let mut iy = ty.floor() as i32;
                            let mut sub_y = ((ty - iy as f32) * 4.0).round() as u8;
                            if sub_y >= 4 {
                                sub_y = 0;
                                iy += 1;
                            }
                            let mask_key = GlyphMaskKey {
                                font_id: font.data.id(),
                                font_index: font.index,
                                glyph: glyph.id,
                                size_bits: size.to_bits(),
                                scale_bits: scale.to_bits(),
                                sub_xy: (sub_x << 2) | sub_y,
                            };
                            let cached = GLYPH_MASKS.with(|c| c.borrow().get(&mask_key).cloned());
                            let entry = match cached {
                                Some(hit) => hit,
                                None => {
                                    let built = self.glyph_path(font, glyph.id, size, coords).and_then(
                                        |path| {
                                            let sx = f32::from(sub_x) * 0.25;
                                            let sy = f32::from(sub_y) * 0.25;
                                            let pb = path.bounds();
                                            let min_x = (pb.left() * scale + sx).floor() as i32 - 1;
                                            let min_y = (pb.top() * scale + sy).floor() as i32 - 1;
                                            let max_x = (pb.right() * scale + sx).ceil() as i32 + 1;
                                            let max_y =
                                                (pb.bottom() * scale + sy).ceil() as i32 + 1;
                                            let w = (max_x - min_x).max(0) as u32;
                                            let h = (max_y - min_y).max(0) as u32;
                                            if w == 0 || h == 0 || w > 192 || h > 192 {
                                                return None;
                                            }
                                            let mut m = Mask::new(w, h)?;
                                            let tr = Transform::from_translate(
                                                sx - min_x as f32,
                                                sy - min_y as f32,
                                            )
                                            .pre_scale(scale, scale);
                                            m.fill_path(&path, FillRule::Winding, true, tr);
                                            Some(Rc::new(CachedGlyphMask {
                                                left: min_x,
                                                top: min_y,
                                                width: w,
                                                height: h,
                                                alpha: m.take().into_boxed_slice(),
                                            }))
                                        },
                                    );
                                    GLYPH_MASKS.with(|c| {
                                        let mut map = c.borrow_mut();
                                        if map.len() >= MAX_CACHED_GLYPH_MASKS {
                                            map.clear();
                                        }
                                        map.insert(mask_key, built.clone());
                                    });
                                    built
                                }
                            };
                            if let Some(mask) = entry {
                                let dst_x = ix + mask.left;
                                let dst_y = iy + mask.top;
                                let bounds = [
                                    dst_x as f32,
                                    dst_y as f32,
                                    (dst_x + mask.width as i32) as f32,
                                    (dst_y + mask.height as i32) as f32,
                                ];
                                match self.reach(bounds) {
                                    Reach::Nowhere => {
                                        self.stats.culled += 1;
                                        continue;
                                    }
                                    Reach::Whole => {
                                        let glyph_color = if highlights.is_empty() {
                                            color
                                        } else {
                                            let inline = glyph.x + glyph.advance * 0.5;
                                            let block =
                                                glyph.y + (metrics.descent - metrics.ascent) * 0.5;
                                            highlights
                                                .iter()
                                                .rev()
                                                .find(|h| {
                                                    h.owner == id
                                                        && h.node == node
                                                        && h.rect.contains(
                                                            origin.x + dx + inline,
                                                            origin.y + dy + block,
                                                        )
                                                })
                                                .map_or(color, |m| m.foreground)
                                        };
                                        blit_glyph_mask(
                                            self.pixmap,
                                            &mask,
                                            dst_x,
                                            dst_y,
                                            glyph_color,
                                        );
                                        self.stats.drawn += 1;
                                        continue;
                                    }
                                    Reach::ClipEdge(_, _) => {}
                                }
                            }
                        }
                        for (outline, tint) in color_glyph::outlines(colors.as_ref(), glyph.id) {
                            let Some(path) = self.glyph_path(font, outline, size, coords) else {
                                continue;
                            };
                            let transform = if vertical {
                                let line = line.metrics();
                                let block = if mode.is_vertical_rl() {
                                    track - glyph.y
                                } else {
                                    line.block_min_coord + line.block_max_coord - glyph.y
                                };
                                // Align the baseline on the device-pixel grid, just
                                // as horizontal runs do. Preserve subpixel advances.
                                let ascent = metrics.ascent * scale;
                                let x = (origin_x + block * scale + ascent).round() - ascent;
                                let y = origin_y + glyph.x * scale;
                                if mode.is_sideways_lr() {
                                    let y =
                                        origin_y + (tree.content_box(id).height - glyph.x) * scale;
                                    let x = (origin_x + (glyph.y - metrics.ascent) * scale).round()
                                        + ascent;
                                    Transform::from_row(0., -scale, scale, 0., x, y)
                                } else if style.writing_mode.is_upright() && mode.is_text_vertical()
                                {
                                    let bounds = path.bounds();
                                    let center = if mode.is_vertical_rl() {
                                        track - (line.block_max_coord + line.block_min_coord) * 0.5
                                    } else {
                                        (line.block_max_coord + line.block_min_coord) * 0.5
                                    };
                                    Transform::from_translate(
                                        origin_x
                                            + (center - bounds.x() - bounds.width() * 0.5) * scale,
                                        y + (size - bounds.height()) * scale * 0.5
                                            - bounds.y() * scale,
                                    )
                                    .pre_scale(scale, scale)
                                } else {
                                    Transform::from_row(0., scale, -scale, 0., x, y)
                                }
                            } else {
                                Transform::from_translate(
                                    origin_x + glyph.x * scale,
                                    (origin_y + (glyph.y - metrics.ascent) * scale).round()
                                        + metrics.ascent * scale,
                                )
                                .pre_scale(scale, scale)
                            };
                            let bounds = transformed_bounds(path.bounds(), transform);
                            let highlight = if highlights.is_empty() {
                                None
                            } else {
                                let inline = glyph.x + glyph.advance * 0.5;
                                let block = glyph.y + (metrics.descent - metrics.ascent) * 0.5;
                                let (x, y) = if mode.is_sideways_lr() {
                                    (block, origin.height - inline)
                                } else if mode.is_vertical_rl() {
                                    (track - block, inline)
                                } else if vertical {
                                    (
                                        line.metrics().block_min_coord
                                            + line.metrics().block_max_coord
                                            - block,
                                        inline,
                                    )
                                } else {
                                    (inline, block)
                                };
                                highlights
                                    .iter()
                                    .rev()
                                    .find(|h| {
                                        h.owner == id
                                            && h.node == node
                                            && h.rect.contains(origin.x + dx + x, origin.y + dy + y)
                                    })
                                    .map(|m| m.foreground.paint())
                            };
                            let layer_paint = tint.map(|c| c.paint());
                            self.draw_clipped(bounds, |pixmap, mask| {
                                pixmap.fill_path(
                                    &path,
                                    layer_paint
                                        .as_ref()
                                        .or(highlight.as_ref())
                                        .unwrap_or(&paint),
                                    FillRule::Winding,
                                    transform,
                                    mask,
                                );
                            });
                        }
                    }
                }
                self.draw_text_lines(&decorations, &run, (origin_x, origin_y), true);
            }
        }
    }

    /// Bounds (output coordinates) around the ink of a run's glyphs, from
    /// where they sit and the box around every glyph of their font, with an
    /// em to spare on each side for outlines that stray past it (variations,
    /// careless fonts); `None` when the font gives no box. Cheaper than the
    /// outlines, so that runs far from the output need none.
    fn run_ink(
        &self,
        bounds: Option<[f32; 4]>,
        size: f32,
        glyphs: impl Iterator<Item = parley::Glyph>,
        origin_x: f32,
        origin_y: f32,
    ) -> Option<[f32; 4]> {
        let [x_min, y_min, x_max, y_max] = bounds?;
        let mut at = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for glyph in glyphs {
            at = [
                at[0].min(glyph.x),
                at[1].min(glyph.y),
                at[2].max(glyph.x),
                at[3].max(glyph.y),
            ];
        }
        if at[0] > at[2] {
            // No glyphs: an empty box, which reaches nowhere.
            return Some([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
        }
        let (scale, em) = (self.scale, size * self.scale);
        // Outlines grow upwards in the font and downwards on the page.
        Some([
            origin_x + at[0] * scale + (x_min - 1.0) * em,
            origin_y + at[1] * scale - (y_max + 1.0) * em,
            origin_x + at[2] * scale + (x_max + 1.0) * em,
            origin_y + at[3] * scale - (y_min - 1.0) * em,
        ])
    }

    /// The box around every glyph of a font (the head table's, which font
    /// tools keep up to date), in ems.
    fn font_box(&mut self, font: &parley::FontData) -> FaceInk {
        *self
            .font_boxes
            .entry((font.data.id(), font.index))
            .or_insert_with(|| {
                use skrifa::raw::TableProvider as _;
                let Ok(face) = skrifa::FontRef::from_index(font.data.as_ref(), font.index) else {
                    return FaceInk::default();
                };
                let bounds = face.head().ok().and_then(|head| {
                    let em = f32::from(head.units_per_em());
                    (em > 0.).then(|| {
                        [head.x_min(), head.y_min(), head.x_max(), head.y_max()]
                            .map(|v| f32::from(v) / em)
                    })
                });
                FaceInk {
                    bounds,
                    layered: face.colr().is_ok() && face.cpal().is_ok(),
                }
            })
    }

    fn glyph_path(
        &mut self,
        font: &parley::FontData,
        glyph: u32,
        size: f32,
        coords: &[i16],
    ) -> Option<Rc<Path>> {
        let key = (font.data.id(), font.index, glyph, size.to_bits());
        let cache = self.glyphs.at(coords);
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
        let path = (|| {
            let font_ref = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
            let outline = font_ref.outline_glyphs().get(skrifa::GlyphId::new(glyph))?;
            let coords: Vec<skrifa::instance::NormalizedCoord> = coords
                .iter()
                .map(|c| skrifa::instance::NormalizedCoord::from_bits(*c))
                .collect();
            let mut pen = PathPen {
                builder: PathBuilder::new(),
            };
            outline
                .draw(
                    skrifa::outline::DrawSettings::unhinted(
                        skrifa::instance::Size::new(size),
                        skrifa::instance::LocationRef::new(&coords),
                    ),
                    &mut pen,
                )
                .ok()?;
            pen.builder.finish()
        })()
        .map(Rc::new);
        cache.insert(key, path.clone());
        path
    }
}

/// Builds a tiny-skia path from a glyph outline, flipping y so that the
/// font's upwards y grows downwards on the page.
pub(crate) struct PathPen {
    pub(crate) builder: PathBuilder,
}

impl skrifa::outline::OutlinePen for PathPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder.move_to(x, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(x, -y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.builder.quad_to(cx0, -cy0, x, -y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.builder.cubic_to(cx0, -cy0, cx1, -cy1, x, -y);
    }
    fn close(&mut self) {
        self.builder.close();
    }
}

#[cfg(test)]
mod tests {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    use catpaw_dom::html::HtmlParseOptions;
    use catpaw_dom::parse_html;
    use catpaw_layout::{BuildInput, Viewport};
    use catpaw_style::{StyleEngine, StyleOptions};

    use super::*;

    /// The system allocator, counting on each thread the allocations of at
    /// least a given size.
    struct Counting;

    thread_local! {
        /// The size counted from, and the count.
        static LARGE: Cell<(usize, usize)> = const { Cell::new((usize::MAX, 0)) };
    }

    fn note(size: usize) {
        let _ = LARGE.try_with(|large| {
            let (from, count) = large.get();
            if size >= from {
                large.set((from, count + 1));
            }
        });
    }

    // SAFETY: every call goes straight to the system allocator.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            note(layout.size());
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            note(layout.size());
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            note(size);
            unsafe { System.realloc(ptr, layout, size) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: Counting = Counting;

    /// What `f` returns, and how many allocations of `bytes` or more it
    /// made.
    fn allocations_of<T>(bytes: usize, f: impl FnOnce() -> T) -> (T, usize) {
        LARGE.with(|large| large.set((bytes, 0)));
        let out = f();
        let (_, count) = LARGE.with(|large| large.replace((usize::MAX, 0)));
        (out, count)
    }

    struct Page {
        dom: Dom,
        tree: LayoutTree,
    }

    fn lay_out(html: &str, width: u32, height: u32) -> Page {
        let result = parse_html(html, &HtmlParseOptions::default());
        let mut engine = StyleEngine::new(&StyleOptions {
            viewport_width: width as f32,
            viewport_height: height as f32,
            ..StyleOptions::default()
        });
        engine.set_quirks_mode(result.dom.quirks_mode());
        engine.restyle(&result.dom);
        let fonts = catpaw_text::shared_fonts();
        let tree = LayoutTree::build(BuildInput {
            image_size: &|_| None,
            dom: &result.dom,
            styles: &engine,
            fonts: &fonts,
            viewport: Viewport {
                width: width as f32,
                height: height as f32,
            },
            window_scroll: (0., 0.),
            scroll_offsets: &HashMap::new(),
        });
        Page {
            dom: result.dom,
            tree,
        }
    }

    fn render_page(page: &Page, width: u32, height: u32, scroll_y: f32) -> (Pixmap, Stats) {
        let options = Options {
            width,
            height,
            scroll: (0.0, scroll_y),
            scale: 1.0,
        };
        render_counting(
            &page.tree,
            &page.dom,
            &options,
            &Content::bitmaps(&|_| None),
        )
    }

    fn words(n: usize) -> String {
        let words = ["glyph", "clip", "edge", "mask", "gjpqy"];
        (0..n)
            .map(|i| words[i % words.len()])
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Pixels inside the rectangle that are not near white.
    fn ink(pixmap: &Pixmap, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> usize {
        y.flat_map(|y| x.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = pixmap.pixel(x, y).expect("inside the pixmap");
                p.red() < 128 || p.green() < 128 || p.blue() < 128
            })
            .count()
    }

    #[test]
    fn text_under_a_clip_shares_one_mask() {
        // Thousands of glyphs in a clip with fractional edges; the text
        // overflows it, so some glyphs cross its edge.
        let html = format!(
            r#"<!doctype html><body style="margin:0;font:14px/18px sans-serif"><div style="margin:10.25px;width:301.5px;height:200.5px;overflow:hidden">{}</div>"#,
            words(1500)
        );
        let page = lay_out(&html, 400, 300);
        let ((pixmap, stats), large) =
            allocations_of(400 * 300, || render_page(&page, 400, 300, 0.0));
        assert!(stats.drawn > 100, "{stats:?}");
        assert!(stats.culled > 0, "{stats:?}");
        // Only glyphs on the clip's edge have it cut into the mask; the
        // rest go through the same opaque buffer.
        assert!(
            stats.masked > 0 && stats.masked * 4 < stats.drawn,
            "{stats:?}"
        );
        assert_eq!(stats.mask_cuts, stats.masked, "{stats:?}");
        assert_eq!(stats.masks_made, 1, "{stats:?}");
        // The pixmap and the one mask: a mask copied per glyph, or made per
        // clip, would show here.
        assert!(
            (1..=2).contains(&large),
            "{large} allocations as big as a mask"
        );
        assert!(ink(&pixmap, 10..312, 10..211) > 1000);
        assert_eq!(ink(&pixmap, 313..400, 0..300), 0, "clipped on the right");
        assert_eq!(ink(&pixmap, 0..400, 212..300), 0, "clipped below");
    }

    #[test]
    fn only_what_reaches_the_output_is_drawn() {
        let html = format!(
            r#"<!doctype html><body style="margin:0;font:14px/18px sans-serif">{}"#,
            (0..150)
                .map(|_| format!("<p>{}</p>", words(30)))
                .collect::<String>()
        );
        let page = lay_out(&html, 400, 300);
        let height = page
            .tree
            .root()
            .map(|r| page.tree.scroll_metrics(r).scroll_height)
            .expect("a root box")
            .ceil() as u32;
        let (_, whole) = render_page(&page, 400, height, 0.0);
        let (pixmap, view) = render_page(&page, 400, 300, 2000.0);
        assert!(whole.drawn > 10_000, "{whole:?}");
        assert!(
            view.drawn > 100 && view.drawn * 20 < whole.drawn,
            "{view:?} of {whole:?}"
        );
        assert!(ink(&pixmap, 0..400, 0..300) > 1000);
    }

    #[test]
    fn only_canvases_that_can_show_are_asked_for() {
        let page = lay_out(
            r#"<!doctype html><body style="margin:0"><canvas width="40" height="30"></canvas><div style="height:2000px"></div><canvas width="40" height="30"></canvas>"#,
            400,
            300,
        );
        let asked = Cell::new(0);
        let replaced = |_| {
            asked.set(asked.get() + 1);
            let mut bitmap = Pixmap::new(40, 30).expect("a bitmap");
            bitmap.fill(tiny_skia::Color::BLACK);
            Some(std::sync::Arc::new(bitmap))
        };
        let options = Options {
            width: 400,
            height: 300,
            scroll: (0.0, 0.0),
            scale: 1.0,
        };
        let pixmap = render_with(&page.tree, &page.dom, &options, &replaced);
        assert_eq!(asked.get(), 1);
        assert!(ink(&pixmap, 0..40, 0..30) > 1000);
    }

    #[test]
    fn nothing_is_visited_inside_a_clip_that_hides_everything() {
        let html = format!(
            r#"<!doctype html><body style="margin:0"><div style="height:0;overflow:hidden">{0}</div><div style="width:0;overflow:hidden">{0}</div><div style="position:absolute;top:5000px;height:50px;overflow:hidden">{0}</div>"#,
            words(2000)
        );
        let page = lay_out(&html, 400, 300);
        let (pixmap, stats) = render_page(&page, 400, 300, 0.0);
        assert_eq!(stats.drawn, 0, "{stats:?}");
        assert!(stats.culled < 10, "{stats:?}");
        assert_eq!(ink(&pixmap, 0..400, 0..300), 0);
    }

    #[test]
    fn a_png_is_encoded_from_the_pixmap_itself() {
        let html = format!(
            r#"<!doctype html><body style="margin:0;font:14px/18px sans-serif"><div style="background:#36c;width:300px;height:200px"></div>{}"#,
            words(300)
        );
        let page = lay_out(&html, 1280, 720);
        let options = Options {
            width: 1280,
            height: 2048,
            scroll: (0.0, 0.0),
            scale: 1.0,
        };
        let pixmap = render_with(&page.tree, &page.dom, &options, &|_| None);
        // What tiny-skia's encoder writes, from a copy, byte for byte.
        let copied = pixmap.clone().encode_png().expect("a PNG");
        // Encoding makes no copy of the pixmap (what rendering allocates,
        // fonts included, differs by platform and is not counted).
        let (png, large) = allocations_of(1280 * 2048 * 4, || encode_png(pixmap));
        assert_eq!(large, 0, "{large} allocations as big as the pixmap");
        assert!(png == copied, "the encodings differ");
    }

    #[test]
    fn a_cut_clip_is_mended() {
        // White text crossing a small clip's edge leaves no ink but has
        // that clip cut into the mask; text drawn later under another clip
        // must not be cut by it.
        let later = r#"<div style="position:absolute;left:0;top:0;width:300px;height:100px;overflow:hidden;font:20px sans-serif">MMMMMMMMMMMM MMMMMMMMMMMM</div>"#;
        let first = r#"<div style="position:absolute;left:0;top:0;width:60.5px;height:30.5px;overflow:hidden;white-space:nowrap;font:20px sans-serif;color:#fff">MMMMMMMMMMMM MMMMMMMMMMMM</div>"#;
        let both = lay_out(
            &format!(r#"<!doctype html><body style="margin:0">{first}{later}"#),
            300,
            100,
        );
        let alone = lay_out(
            &format!(r#"<!doctype html><body style="margin:0">{later}"#),
            300,
            100,
        );
        let (with_cut, stats) = render_page(&both, 300, 100, 0.0);
        let (without, _) = render_page(&alone, 300, 100, 0.0);
        assert!(stats.mask_cuts > 0, "{stats:?}");
        assert!(ink(&without, 0..300, 0..100) > 500);
        assert!(with_cut.data() == without.data());
    }
    /// Pixels inside the rectangle that are clearly blue.
    fn blue(pixmap: &Pixmap, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> usize {
        y.flat_map(|y| x.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = pixmap.pixel(x, y).expect("inside the pixmap");
                p.blue() > 150 && p.red() < 100
            })
            .count()
    }

    /// The content box of the element with `id`, in whole pixels.
    fn content_of(page: &Page, id: &str) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
        let node = page
            .dom
            .descendants(page.dom.document())
            .find(|&n| page.dom.attr(n, "id") == Some(id))
            .expect("the element");
        let b = page.tree.box_of(node).expect("a box");
        let r = page.tree.content_box(b);
        (
            r.x.ceil() as u32..r.right().floor() as u32,
            r.y.ceil() as u32..r.bottom().floor() as u32,
        )
    }

    #[test]
    fn controls_show_what_they_hold() {
        let page = lay_out(
            r#"<!doctype html><body style="margin:10px"><input id="name" value="Ada Lovelace"><input id="empty"><input type="checkbox" id="on" checked><input type="checkbox" id="off"><input type="submit" id="go" value="Log in"><select id="pick"><option>First choice</option></select>"#,
            600,
            200,
        );
        let dom = &page.dom;
        let controls = |node: NodeId| -> Option<ControlFace> {
            let kind = dom.attr(node, "type").unwrap_or("");
            if dom.is_html_element(node, "select") {
                return Some(ControlFace::DropDown {
                    label: "First choice".to_string(),
                });
            }
            if !dom.is_html_element(node, "input") {
                return None;
            }
            Some(match kind {
                "checkbox" => ControlFace::Check {
                    radio: false,
                    checked: dom.attr(node, "checked").is_some(),
                },
                "submit" => ControlFace::Button {
                    label: dom.attr(node, "value").unwrap_or("").to_string(),
                },
                _ => ControlFace::Field {
                    text: dom.attr(node, "value").unwrap_or("").to_string(),
                    placeholder: false,
                },
            })
        };
        let focused = dom
            .descendants(dom.document())
            .find(|&n| dom.attr(n, "id") == Some("empty"));
        let options = Options {
            width: 600,
            height: 200,
            scroll: (0.0, 0.0),
            scale: 1.0,
        };
        let content = Content {
            replaced: &|_| None,
            vector: &|_| None,
            fragment_effect: None,
            background: &|_| None,
            controls: &controls,
            highlights: &[],
            focused,
        };
        let (pixmap, _) = render_counting(&page.tree, &page.dom, &options, &content);
        let (x, y) = content_of(&page, "name");
        assert!(ink(&pixmap, x, y) > 60, "a field shows its value");
        let (x, y) = content_of(&page, "go");
        assert!(ink(&pixmap, x, y) > 40, "a button shows its label");
        let (x, y) = content_of(&page, "pick");
        assert!(ink(&pixmap, x, y) > 60, "a drop-down shows its option");
        let (x, y) = content_of(&page, "on");
        assert!(blue(&pixmap, x, y) > 40, "a checked box is filled");
        let (x, y) = content_of(&page, "off");
        assert_eq!(blue(&pixmap, x, y), 0, "an unchecked box is not");
        // The empty field is focused: a caret inside, a ring around.
        let (x, y) = content_of(&page, "empty");
        assert!(ink(&pixmap, x.clone(), y.clone()) > 4, "a caret");
        let above = y.start.saturating_sub(6)..y.start.saturating_sub(2);
        assert!(blue(&pixmap, x, above) > 20, "a focus ring");
        // Without what the page knows, controls are empty boxes.
        let (bare, _) = render_counting(
            &page.tree,
            &page.dom,
            &options,
            &Content::bitmaps(&|_| None),
        );
        let (x, y) = content_of(&page, "name");
        assert_eq!(ink(&bare, x, y), 0);
    }
}
