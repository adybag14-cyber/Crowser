//! Inline formatting contexts: the text, inline elements, atomic inline
//! boxes and pseudo-element text of a block container, shaped and broken
//! into lines by Parley.
//!
//! What goes into Parley is recorded first ([`Ops`]). Shaping is the
//! costly part of a layout, so a context whose record equals one of the
//! last layout's takes that one's shaped text ([`Shaped`]) instead of
//! shaping it again.

use rustc_hash::{FxHashMap, FxHasher};
use std::borrow::Cow;
use std::collections::HashMap;

use std::hash::{Hash, Hasher};

use catpaw_dom::{Dom, NodeId, NodeTable};
use catpaw_style::StyleEngine;
use catpaw_text::parley;
use catpaw_text::parley::style::{
    FontFamily, FontFamilyName, FontFeatures, FontVariations, GenericFamily, LineHeight,
    OverflowWrap, StyleProperty, TextStyle, TextWrapMode, WhiteSpaceCollapse, WordBreak,
};
use catpaw_text::{Brush, Fonts};
use style::computed_values::text_wrap_mode::T as StyloTextWrapMode;
use style::computed_values::white_space_collapse::T as StyloWhiteSpaceCollapse;
use style::properties::ComputedValues;
use style::servo_arc::Arc;
use style::values::computed::font::{GenericFontFamily, SingleFontFamily};
use style::values::computed::{
    LineBreak, OverflowWrap as StyloOverflowWrap, TextTransform, WordBreak as StyloWordBreak,
};

use crate::{BoxId, LayoutTree};

/// Text a `::before` or `::after` contributes.
pub(crate) struct PseudoText {
    pub source: TextSource,
    pub owner: NodeId,
    pub text: String,
    pub style: Arc<ComputedValues>,
}

/// One inline-level thing in a block container.
pub(crate) enum InlineItem {
    Text(NodeId),
    /// An inline box (a `span`): its content is shaped in this context.
    Element {
        node: NodeId,
        style: Arc<ComputedValues>,
        children: Vec<InlineItem>,
        first: bool,
        last: bool,
    },
    /// An atomic inline-level box (an `inline-block`, an image): laid out
    /// by Taffy, placed by Parley.
    Atomic(BoxId),
    Pseudo(PseudoText),
}

/// Inputs affecting the line positions left in an otherwise unchanged,
/// unfragmented paragraph. Never reuse float bands or changed edges.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LineInputs {
    pub width: f32,
    pub indent: f32,
    pub options: parley::layout::IndentOptions,
    pub alignment: parley::Alignment,
    pub last: Option<parley::Alignment>,
}

/// Generated text shares the originating DOM node for hit testing,
/// but uses the computed values of its own pseudo-element for painting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum TextSource {
    Element = 0,
    Before,
    After,
}

/// The shaped content of an inline root.
pub(crate) struct InlineContext {
    pub layout: parley::Layout<Brush>,
    pub text: String,
    /// The atomic boxes, in the order Parley knows them.
    pub boxes: Vec<BoxId>,
    /// From the top of the content box to the bottom of the lowest line,
    /// once the lines are broken (lines beside floats sit lower than
    /// Parley's own height, a sum of line heights, says).
    pub height: f32,
    /// What was pushed to Parley for it.
    pub ops: Ops,
    /// The box of the last layout whose shaped text it took, if it did.
    pub reused_from: Option<BoxId>,
    /// Reusing glyphs alone does not prove that the line or box geometry
    /// can be transplanted. A style change still needs a fresh layout.
    pub requires_layout: bool,
    pub line_inputs: Option<LineInputs>,
    /// Last final parent constraints, only for uninterrupted inline flow.
    /// Reused shaping records never transfer the previous parent's inputs.
    pub flow_input: Option<taffy::LayoutInput>,
    pub kept_lines: bool,
}

/// The brush of a run of text: the node whose text it is.
pub(crate) fn brush_for(node: NodeId) -> Brush {
    Brush {
        node: slotmap::Key::data(&node).as_ffi(),
    }
}

// Live slotmap keys have odd generations. Use the free generation bit in
// the brush only and restore the exact key before any arena lookup.
const GENERATION: u64 = 1u64 << 32;
pub(crate) fn is_initial(brush: Brush) -> bool {
    brush.node & GENERATION == 0
}
pub(crate) fn node_of_brush(brush: Brush) -> NodeId {
    slotmap::KeyData::from_ffi(brush.node | GENERATION).into()
}

/// One thing pushed to Parley's tree builder.
#[derive(Clone)]
enum Op {
    /// A span in these computed values (compared by identity: the same
    /// values make the same text style) and brush.
    Span(Arc<ComputedValues>, Brush, TextSource),
    /// A span that only changes the brush.
    BrushSpan(Brush),
    Pop,
    /// Text: what `Ops::text` holds up to this offset since the last text.
    Text(usize),
    /// An atomic inline box for this element. Parley only places it, so
    /// what is inside does not matter to the shaping.
    InlineBox(Option<NodeId>),
    /// Inline start/end edge reservation. These positions have no DOM box.
    Edge(Arc<ComputedValues>, bool),
    /// A non-DOM advance at one edge of a ruby base.
    RubySpace(f32),
}

impl PartialEq for Op {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Op::Span(a, x, p), Op::Span(b, y, q)) => p == q && Arc::ptr_eq(a, b) && x == y,
            (Op::BrushSpan(x), Op::BrushSpan(y)) => x == y,
            (Op::Pop, Op::Pop) => true,
            (Op::Text(a), Op::Text(b)) => a == b,
            (Op::InlineBox(a), Op::InlineBox(b)) => a == b,
            (Op::RubySpace(a), Op::RubySpace(b)) => a.to_bits() == b.to_bits(),
            (Op::Edge(a, x), Op::Edge(b, y)) => Arc::ptr_eq(a, b) && x == y,
            _ => false,
        }
    }
}

const MAX_SPAN_OPS: usize = 32;

/// What an inline formatting context pushes to Parley, in order: equal
/// records shape to equal layouts (the fonts do not change).
#[derive(Clone)]
pub(crate) struct Ops {
    /// The style and brush of the root.
    root: (Arc<ComputedValues>, Brush),
    break_language: Option<&'static str>,
    items: Vec<Op>,
    pub clear_breaks: Vec<(usize, taffy::Clear)>,
    pub annotated: bool,
    // Text nodes carry the cumulative raise from the root baseline.
    // Inline elements carry their own alignment relative to the immediate
    // parent. The two kinds use disjoint DOM keys.
    pub shifts: Option<Box<HashMap<NodeId, f32>>>,
    pub emphasis_under: HashMap<NodeId, bool>,
    /// The text of the `Text` items, end to end.
    text: String,
    /// A hash of all of it, filled in by `finish`.
    pub hash: u64,
}

impl PartialEq for Ops {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
            && Arc::ptr_eq(&self.root.0, &other.root.0)
            && self.root.1 == other.root.1
            && self.break_language == other.break_language
            && self.clear_breaks == other.clear_breaks
            && self.annotated == other.annotated
            && self.shifts == other.shifts
            && self.emphasis_under == other.emphasis_under
            && self.items == other.items
            && self.text == other.text
    }
}

/// A line-edge-aligned inline is moved as a unit. Track distances
/// relative to its baseline before applying the line's final offset.
#[derive(Clone, Copy)]
struct EdgeGroup {
    span: usize,
    bottom: bool,
    above: f32,
    below: f32,
    shift: f32,
}

pub(crate) struct PlacedAtomic {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub line_top: f32,
    pub line_bottom: f32,
}

impl InlineContext {
    /// Rebuild the unaligned runs using only boundaries from this
    /// paragraph. A later layout at another width starts from the
    /// original unwrapped content, including its intrinsic advances.
    pub(crate) fn shape_for_breaks(&mut self, tree: &LayoutTree, edges: &mut Vec<usize>) {
        let mut fonts = tree.fonts.lock().unwrap_or_else(|e| e.into_inner());
        fonts.layout_cx.swap_spacing_boundaries(edges);
        let (layout, text) = self.ops.shape(&mut fonts, &self.boxes);
        fonts.layout_cx.swap_spacing_boundaries(edges);
        debug_assert_eq!(self.text, text);
        self.layout = layout;
        self.kept_lines = false;
        self.line_inputs = None;
    }

    /// Gather only boundaries which can affect CJK punctuation.
    pub(crate) fn punctuation_breaks(&self) -> Vec<usize> {
        if self.layout.len() < 2 || self.text.is_ascii() {
            return Vec::new();
        }
        self.layout.lines().skip(1).filter_map(|line|{
            let i=line.text_range().start;
            let prev=self.text.get(..i)?.chars().next_back()?;
            let next=self.text.get(i..)?.chars().next()?;
            if matches!(prev,'\r'|'\n'|'\u{2028}'|'\u{2029}'){return None;}
            let mark=|c:char|matches!(c,'\u{2018}'..='\u{201d}'|'\u{3000}'..='\u{303f}'|'\u{ff01}'..='\u{ff60}');
            (mark(prev)||mark(next)).then_some(i)
        }).collect()
    }

    /// Resolve a nested inline's top or bottom alignment per line.
    /// Atomic descendants keep their baseline offsets relative to one
    /// another within the spanning fragment.
    pub(crate) fn place_atomic(&self, tree: &LayoutTree) -> Vec<PlacedAtomic> {
        use style::values::generics::box_::{BaselineShift as Shift, BaselineShiftKeyword as K};
        fn offset(style: &ComputedValues) -> Option<f32> {
            match style.clone_baseline_shift() {
                Shift::Length(v) => Some(
                    -v.resolve(style::values::computed::Length::new(
                        crate::construct::line_height_px(style),
                    ))
                    .px(),
                ),
                Shift::Keyword(K::Sub) => Some(style.get_font().font_size.used_size.0.px() * 0.2),
                Shift::Keyword(K::Super) => {
                    Some(-style.get_font().font_size.used_size.0.px() * 0.34)
                }
                _ => None,
            }
        }
        let mut placed = Vec::with_capacity(self.boxes.len());
        if self.boxes.is_empty() {
            return placed;
        }
        let mut groups = Vec::new();
        let mut stack = Vec::new();
        let mut current: Option<EdgeGroup> = None;
        for (span, op) in self.ops.items.iter().enumerate() {
            match op {
                Op::Span(style, _, _) => {
                    stack.push(current);
                    if let Shift::Keyword(key @ (K::Top | K::Bottom)) = style.clone_baseline_shift()
                    {
                        let half = crate::construct::line_height_px(style) * 0.5;
                        let middle = style.get_font().font_size.used_size.0.px() * 0.3;
                        current = Some(EdgeGroup {
                            span,
                            bottom: matches!(key, K::Bottom),
                            above: half + middle,
                            below: half - middle,
                            shift: 0.,
                        });
                    } else if let Some(group) = &mut current {
                        group.shift += offset(style).unwrap_or(0.);
                    }
                }
                Op::BrushSpan(_) => stack.push(current),
                Op::Pop => current = stack.pop().flatten(),
                Op::InlineBox(_) => groups.push(current),
                _ => {}
            }
        }
        // Visual order can differ from DOM order. Avoid a quadratic search
        // for the original child and its margins on long inline lists.
        let index = if self.boxes.len() > 8 {
            Some(
                self.boxes
                    .iter()
                    .enumerate()
                    .map(|(i, key)| (slotmap::Key::data(key).as_ffi(), i))
                    .collect::<HashMap<_, _>>(),
            )
        } else {
            None
        };
        let mut limits = HashMap::<usize, (f32, f32)>::new();
        let mut aligned = Vec::new();
        for line in self.layout.lines() {
            limits.clear();
            let metrics = line.metrics();
            for item in line.items() {
                let parley::PositionedLayoutItem::InlineBox(b) = item else {
                    continue;
                };
                if b.id == 0 {
                    continue;
                }
                let Some(i) = (match &index {
                    Some(map) => map.get(&b.id).copied(),
                    None => self
                        .boxes
                        .iter()
                        .position(|key| slotmap::Key::data(key).as_ffi() == b.id),
                }) else {
                    continue;
                };
                let mut y = b.y;
                if let Some(Some(group)) = groups.get(i)
                    && let Some(delta) = offset(&tree.boxes[self.boxes[i]].style)
                {
                    let bottom = group.shift + delta;
                    y = bottom - b.height;
                    let bounds = limits
                        .entry(group.span)
                        .or_insert((-group.above, group.below));
                    bounds.0 = bounds.0.min(y);
                    bounds.1 = bounds.1.max(bottom);
                    aligned.push((placed.len(), *group));
                }
                placed.push(PlacedAtomic {
                    index: i,
                    x: b.x,
                    y,
                    line_top: metrics.block_min_coord,
                    line_bottom: metrics.block_max_coord,
                });
            }
            for (i, group) in aligned.drain(..) {
                let (top, bottom) = limits[&group.span];
                placed[i].y += if group.bottom {
                    metrics.block_max_coord - bottom
                } else {
                    metrics.block_min_coord - top
                };
            }
        }
        placed
    }
}

impl Ops {
    fn new(style: Arc<ComputedValues>, brush: Brush) -> Self {
        Self {
            root: (style, brush),
            break_language: None,
            items: Vec::new(),
            clear_breaks: Vec::new(),
            annotated: false,
            shifts: None,
            emphasis_under: HashMap::new(),
            text: String::new(),
            hash: 0,
        }
    }

    pub(crate) fn atomic_line_height(&self) -> f32 {
        match self.root.0.get_font().line_height {
            style::values::computed::font::LineHeight::Normal => 0.,
            _ => crate::construct::line_height_px(&self.root.0),
        }
    }

    fn push_span(&mut self, style: &Arc<ComputedValues>, brush: Brush) {
        self.items
            .push(Op::Span(style.clone(), brush, TextSource::Element));
    }

    fn push_brush_span(&mut self, brush: Brush) {
        self.items.push(Op::BrushSpan(brush));
    }

    fn pop(&mut self) {
        self.items.push(Op::Pop);
    }

    fn push_text(&mut self, text: &str) {
        self.text.push_str(text);
        self.items.push(Op::Text(self.text.len()));
    }

    /// Ends text written straight into `self.text` since `start`, if any
    /// was.
    fn end_text(&mut self, start: usize) {
        if self.text.len() > start {
            self.items.push(Op::Text(self.text.len()));
        }
    }

    fn push_inline_box(&mut self, node: Option<NodeId>) {
        self.items.push(Op::InlineBox(node));
    }

    fn finish(&mut self) {
        // The hash is only a bucket index. Rebinding checks the full
        // record and all brush owners, including their generations.
        let mut hasher = FxHasher::default();
        // Style identity is checked after looking up the text and node
        // sequence. A color or dimension change need not invalidate shaping.
        self.root.1.hash(&mut hasher);
        self.break_language.hash(&mut hasher);
        for op in &self.items {
            match op {
                Op::Span(_, brush, source) => {
                    0u8.hash(&mut hasher);
                    source.hash(&mut hasher);
                    brush.hash(&mut hasher);
                }
                Op::BrushSpan(brush) => {
                    1u8.hash(&mut hasher);
                    brush.hash(&mut hasher);
                }
                Op::Pop => 2u8.hash(&mut hasher),
                Op::Text(end) => {
                    3u8.hash(&mut hasher);
                    end.hash(&mut hasher);
                }
                Op::Edge(_, start) => {
                    5u8.hash(&mut hasher);
                    start.hash(&mut hasher);
                }
                Op::RubySpace(w) => {
                    6u8.hash(&mut hasher);
                    w.to_bits().hash(&mut hasher);
                }
                Op::InlineBox(node) => {
                    4u8.hash(&mut hasher);
                    node.hash(&mut hasher);
                }
            }
        }
        self.text.hash(&mut hasher);
        self.hash = hasher.finish();
    }

    fn matches_style(a: &Arc<ComputedValues>, b: &Arc<ComputedValues>, brush: Brush) -> bool {
        Arc::ptr_eq(a, b)
            || (a.writing_mode == b.writing_mode
                && a.clone_unicode_bidi() == b.clone_unicode_bidi()
                && a.clone_line_break() == b.clone_line_break()
                && a.clone_white_space_collapse() == b.clone_white_space_collapse()
                && a.clone_tab_size() == b.clone_tab_size()
                && ((std::ptr::eq(a.get_font(), b.get_font())
                    && std::ptr::eq(a.get_inherited_text(), b.get_inherited_text()))
                    || text_style(a, brush) == text_style(b, brush)))
    }

    // The single-run shortcut can reuse the entire operation buffer.
    // Mixed spans must first record all owners and style boundaries.
    fn plain_text(&self) -> Option<(Brush, Option<&Arc<ComputedValues>>)> {
        if self.annotated
            || self.shifts.is_some()
            || self.text.is_empty()
            || !self.clear_breaks.is_empty()
            || !self.emphasis_under.is_empty()
            || is_initial(self.root.1)
        {
            return None;
        }
        let [span, Op::Text(end), Op::Pop] = self.items.as_slice() else {
            return None;
        };
        if *end != self.text.len() {
            return None;
        }
        let (brush, style) = match span {
            Op::Span(style, brush, TextSource::Element) => (*brush, Some(style)),
            Op::BrushSpan(brush) => (*brush, None),
            _ => return None,
        };
        (!is_initial(brush) && brush != self.root.1).then_some((brush, style))
    }

    /// Bound the record size and the cost of checking a brush map. A
    /// short unannotated sequence of spans can be rebound even if every
    /// DOM node was recreated. Match all operations before accepting it.
    fn simple_spans(&self) -> bool {
        !self.annotated
            && self.shifts.is_none()
            && self.clear_breaks.is_empty()
            && self.emphasis_under.is_empty()
            && !self.text.is_empty()
            && self.text.len() <= 256
            && self.text.is_ascii()
            && self.items.len() <= MAX_SPAN_OPS
            && !is_initial(self.root.1)
            && self.items.iter().all(|op| match op {
                Op::Span(_, brush, TextSource::Element) => !is_initial(*brush),
                Op::Text(_) | Op::Pop | Op::Edge(..) => true,
                _ => false,
            })
    }

    fn content_hash(&self) -> Option<u64> {
        (self.plain_text().is_some() || self.simple_spans()).then(|| Self::hash_text(&self.text))
    }

    fn hash_text(text: &str) -> u64 {
        let mut h = FxHasher::default();
        text.hash(&mut h);
        h.finish()
    }

    fn rebind(&self, next: &Self, layout: &mut parley::Layout<Brush>) -> bool {
        let (Some((old, style)), Some((new, next_style))) = (self.plain_text(), next.plain_text())
        else {
            return self.rebind_spans(next, layout);
        };
        if self.text != next.text
            || self.break_language != next.break_language
            || !Self::matches_style(&self.root.0, &next.root.0, self.root.1)
            || !match (style, next_style) {
                (Some(a), Some(b)) => Self::matches_style(a, b, old),
                (None, None) => true,
                _ => false,
            }
        {
            return false;
        }
        self.update_brushes(layout, old, new, next.root.1)
    }

    fn rebind_spans(&self, next: &Self, layout: &mut parley::Layout<Brush>) -> bool {
        if !self.simple_spans()
            || !next.simple_spans()
            || self.text != next.text
            || self.items.len() != next.items.len()
            || self.break_language != next.break_language
            || !Self::matches_style(&self.root.0, &next.root.0, self.root.1)
        {
            return false;
        }
        let mut owners = [(self.root.1, next.root.1); MAX_SPAN_OPS + 1];
        let mut len = 1;
        for (old, new) in self.items.iter().zip(&next.items) {
            match (old, new) {
                (Op::Span(a, x, _), Op::Span(b, y, _)) if Self::matches_style(a, b, *x) => {
                    if owners[..len].iter().any(|(a, b)| (*a == *x) != (*b == *y)) {
                        return false;
                    }
                    owners[len] = (*x, *y);
                    len += 1;
                }
                // Edge widths are resolved again before line layout.
                (Op::Edge(_, a), Op::Edge(_, b)) if a == b => {}
                _ if old == new => {}
                _ => return false,
            }
        }
        Self::remap(layout, |b| {
            owners[..len].iter().find(|(old, _)| *old == b).map(|p| p.1)
        })
    }

    fn update_brushes(
        &self,
        layout: &mut parley::Layout<Brush>,
        old: Brush,
        new: Brush,
        root: Brush,
    ) -> bool {
        Self::remap(layout, |b| {
            if b == old {
                Some(new)
            } else {
                (b == self.root.1).then_some(root)
            }
        })
    }

    fn remap(layout: &mut parley::Layout<Brush>, owner: impl Fn(Brush) -> Option<Brush>) -> bool {
        if layout.styles().iter().any(|s| {
            owner(s.brush).is_none()
                || s.underline
                    .as_ref()
                    .is_some_and(|d| owner(d.brush).is_none())
                || s.strikethrough
                    .as_ref()
                    .is_some_and(|d| owner(d.brush).is_none())
        }) {
            return false;
        }
        layout.remap_brushes(|b| owner(*b).expect("checked brush"));
        true
    }

    /// Compare all non-text inputs to shape(). Changing typography,
    /// direction or word boundaries must never reuse an incompatible run.
    fn same_shaping(&self, other: &Self) -> bool {
        self.hash == other.hash
            && self.root.1 == other.root.1
            && self.break_language == other.break_language
            && self.clear_breaks == other.clear_breaks
            && self.annotated == other.annotated
            && self.shifts == other.shifts
            && self.emphasis_under == other.emphasis_under
            && self.text == other.text
            && self.items.len() == other.items.len()
            && Self::matches_style(&self.root.0, &other.root.0, self.root.1)
            && self
                .items
                .iter()
                .zip(&other.items)
                .all(|(a, b)| match (a, b) {
                    (Op::Span(s, x, p), Op::Span(t, y, q)) => {
                        p == q && x == y && Self::matches_style(s, t, *x)
                    }
                    (Op::Edge(_, x), Op::Edge(_, y)) => x == y,
                    _ => a == b,
                })
    }

    /// Replays the record into Parley and shapes it. `boxes` are the
    /// atomic boxes, in order.
    fn shape(&self, fonts: &mut Fonts, boxes: &[BoxId]) -> (parley::Layout<Brush>, String) {
        let Fonts { font_cx, layout_cx } = fonts;
        // A sole text node normally has exactly the block's style.
        // Resolve it once, with the text brush. Preserve the full Ops
        // record for ownership comparisons and later rebinding.
        let (brush, items) = match self.plain_text() {
            Some((brush, Some(style))) if Arc::ptr_eq(style, &self.root.0) => {
                (brush, &self.items[1..2])
            }
            _ => (self.root.1, self.items.as_slice()),
        };
        let mut root = text_style(&self.root.0, brush);
        root.locale = self.break_language.and_then(|s| s.parse().ok());
        root.punctuation_placement = match self.break_language {
            Some("zh-Hant") => parley::PunctuationPlacement::Centered,
            Some("zh") => parley::PunctuationPlacement::Edge,
            _ => parley::PunctuationPlacement::CenteredColons,
        };
        let mut builder = layout_cx.tree_builder(font_cx, 1.0, true, &root);
        let infer =
            self.root.0.clone_unicode_bidi() == style::computed_values::unicode_bidi::T::Plaintext;
        builder.set_paragraph_rtl((!infer).then_some(!self.root.0.writing_mode.is_bidi_ltr()));
        // White space is collapsed before, by the CSS rules; Parley gets
        // the text as it should be shown.
        builder.set_white_space_mode(WhiteSpaceCollapse::Preserve);
        use icu_segmenter::options::{LineBreakOptions, LineBreakStrictness};
        let strictness = match self.root.0.clone_line_break() {
            LineBreak::Loose => Some(LineBreakStrictness::Loose),
            LineBreak::Normal => Some(LineBreakStrictness::Normal),
            LineBreak::Strict | LineBreak::Auto | LineBreak::Anywhere => None,
        };
        if let Some(strictness) = strictness {
            let locale = self.break_language.and_then(|tag| tag.parse().ok());
            let mut options = LineBreakOptions::default();
            options.strictness = Some(strictness);
            options.content_locale = locale.as_ref();
            builder.set_line_break_options(options);
        }
        use parley::layout::{SpacePolicy, TabSize};
        use style::values::computed::length::NonNegativeLengthOrNumber;
        let policy = |s: &ComputedValues| SpacePolicy {
            preserve: match s.clone_white_space_collapse() {
                StyloWhiteSpaceCollapse::BreakSpaces => Some(true),
                StyloWhiteSpaceCollapse::Preserve => Some(false),
                _ => None,
            },
            anywhere: s.clone_line_break() == LineBreak::Anywhere,
            tab_size: match s.clone_tab_size() {
                NonNegativeLengthOrNumber::Length(l) => TabSize::Length(l.0.px()),
                NonNegativeLengthOrNumber::Number(n) => TabSize::Spaces(n.0),
            },
        };
        let base = policy(&self.root.0);
        let mut modes = HashMap::new();
        let mut text_start = 0;
        let mut boxes = boxes.iter();
        let mut preceding_span = None;
        for op in items {
            match op {
                Op::Span(style, brush, source) => {
                    let space = policy(style);
                    if space != base {
                        modes.insert((brush.node, *source as u8), space);
                    }
                    // Consecutive opens (possibly separated by a margin
                    // edge) use the current span's resolved font and
                    // features when only the text owner differs.
                    if preceding_span == Some((style.heap_ptr(), *source)) {
                        builder.push_style_modification_span(&[StyleProperty::Brush(*brush)]);
                    } else {
                        let mut span = text_style(style, *brush);
                        span.punctuation_placement = root.punctuation_placement;
                        span.locale = root.locale;
                        builder.push_tagged_span(span, *source as u8);
                    }
                    preceding_span = Some((style.heap_ptr(), *source));
                }
                Op::BrushSpan(brush) => {
                    preceding_span = None;
                    builder.push_style_modification_span(&[StyleProperty::Brush(*brush)]);
                }
                Op::Pop => {
                    preceding_span = None;
                    builder.pop_style_span();
                }
                Op::Text(end) => {
                    builder.push_text(&self.text[text_start..*end]);
                    text_start = *end;
                }
                Op::Edge(_, _) | Op::RubySpace(_) => builder.push_inline_box(parley::InlineBox {
                    id: 0,
                    kind: parley::InlineBoxKind::InFlow,
                    index: 0,
                    width: 0.,
                    height: 0.,
                }),
                Op::InlineBox(_) => {
                    let id = boxes.next().expect("one box per inline box");
                    builder.push_inline_box(parley::InlineBox {
                        id: slotmap::Key::data(id).as_ffi(),
                        kind: parley::InlineBoxKind::InFlow,
                        index: 0,
                        width: 0.0,
                        height: 0.0,
                    });
                }
            }
        }
        let (mut layout, text) = builder.build();
        layout.set_initial_wrap_mode(root.text_wrap_mode);
        if base.preserve.is_some() || base.anywhere || !modes.is_empty() {
            layout.set_tagged_space_policy(|brush, tag| {
                modes.get(&(brush.node, tag)).copied().unwrap_or(base)
            });
        }
        (layout, text)
    }
}

/// A context's shaped text, kept from one layout to the next: its layout
/// (with the lines last broken), the text Parley saw and the height of
/// those lines, and the box it was in.
struct Shaped {
    layout: parley::Layout<Brush>,
    text: String,
    height: f32,
    line_inputs: Option<LineInputs>,
    from: BoxId,
}

/// The previous layout's inline contexts occupy a single allocation.
/// Hash collisions form short index chains. No comparison assumes that
/// equal hashes imply equal styles, text, owners, or break opportunities.
struct CachedText {
    ops: Ops,
    shaped: Option<Shaped>,
    next: Option<usize>,
}

pub(crate) struct ShapedCache {
    entries: Vec<CachedText>,
    // The keys are already hashes. Full text and shape comparisons are
    // mandatory even for a unique candidate.
    heads: FxHashMap<u64, usize>,
    by_text: FxHashMap<u64, Option<usize>>,
    styles: SimpleStyles,
}

// Retaining both Arcs makes a pointer comparison safe across repeated
// matches, even when every DOM owner has been replaced.
#[derive(Default)]
pub(crate) struct SimpleStyles {
    compatible: Option<(Arc<ComputedValues>, Arc<ComputedValues>)>,
}

// The shaping cache stores collapsed text. Both ends must be trimmed,
// with at most one ordinary space between printable ASCII runs.
fn simple_ascii(text: &str) -> bool {
    let mut space = true;
    for b in text.bytes() {
        match b {
            b'!'..=b'~' => space = false,
            b' ' if !space => space = true,
            _ => return false,
        }
    }
    !space
}

impl ShapedCache {
    pub(crate) fn with_capacity(count: usize) -> Self {
        Self {
            styles: SimpleStyles::default(),
            entries: Vec::with_capacity(count),
            heads: FxHashMap::with_capacity_and_hasher(count, Default::default()),
            by_text: FxHashMap::with_capacity_and_hasher(count, Default::default()),
        }
    }

    /// Do not turn a long-lived page into a history of removed text.
    /// Only small, fully laid-out records survive a removal-only edit.
    pub(crate) fn remember(&mut self, from: BoxId, context: InlineContext) {
        if self.entries.len() < 512
            && context.line_inputs.is_some()
            && context.boxes.is_empty()
            && context.ops.simple_spans()
        {
            self.insert(from, context);
        }
    }

    pub(crate) fn insert(&mut self, from: BoxId, context: InlineContext) {
        if let Some(key) = context.ops.content_hash() {
            self.by_text
                .entry(key)
                .and_modify(|v| *v = None)
                .or_insert(Some(self.entries.len()));
        }
        let key = context.ops.hash;
        let head = self.heads.get(&key).copied();
        let mut current = head;
        while let Some(index) = current {
            let old = &mut self.entries[index];
            if old.ops == context.ops {
                // Ambiguous records must not borrow one another's lines.
                old.shaped = None;
                return;
            }
            current = old.next;
        }
        let shaped = Shaped {
            layout: context.layout,
            text: context.text,
            height: context.height,
            line_inputs: context.line_inputs,
            from,
        };
        self.heads.insert(key, self.entries.len());
        self.entries.push(CachedText {
            ops: context.ops,
            shaped: Some(shaped),
            next: head,
        });
    }

    /// One untransformed text node with a unique reusable record can
    /// retain both its string buffer and its operation vector. Process
    /// complex white space, text transforms and decoration normally.
    pub(crate) fn take_simple(
        &mut self,
        text: &str,
        root: &Arc<ComputedValues>,
        owner: Brush,
        brush: Brush,
    ) -> Option<InlineContext> {
        let i = (*self.by_text.get(&Ops::hash_text(text))?)?;
        let candidate = &mut self.entries[i];
        let exact = self.styles.bind(
            &mut candidate.ops,
            &mut candidate.shaped.as_mut()?.layout,
            text,
            root,
            owner,
            brush,
        )?;
        let shaped = candidate.shaped.take()?;
        let ops = std::mem::replace(&mut candidate.ops, Ops::new(root.clone(), owner));
        Some(InlineContext {
            layout: shaped.layout,
            text: shaped.text,
            boxes: Vec::new(),
            height: shaped.height,
            ops,
            reused_from: Some(shaped.from),
            requires_layout: !exact,
            line_inputs: shaped.line_inputs,
            flow_input: None,
            kept_lines: shaped.line_inputs.is_some(),
        })
    }

    fn take(&mut self, ops: &Ops) -> Option<(Shaped, bool)> {
        if let Some(&head) = self.heads.get(&ops.hash) {
            let mut next = Some(head);
            while let Some(i) = next {
                let candidate = &mut self.entries[i];
                if candidate.ops == *ops {
                    return candidate.shaped.take().map(|value| (value, true));
                }
                next = candidate.next;
            }
            let candidate = &mut self.entries[head];
            if candidate.next.is_none() && candidate.ops.same_shaping(ops) {
                return candidate.shaped.take().map(|value| (value, false));
            }
        }
        let index = self.by_text.get(&ops.content_hash()?)?.as_ref()?;
        let candidate = &mut self.entries[*index];
        if candidate
            .ops
            .rebind(ops, &mut candidate.shaped.as_mut()?.layout)
        {
            return candidate.shaped.take().map(|value| (value, false));
        }
        None
    }
}

impl SimpleStyles {
    /// Return whether even the original style and brush IDs matched.
    fn bind(
        &mut self,
        source: &mut Ops,
        layout: &mut parley::Layout<Brush>,
        text: &str,
        root: &Arc<ComputedValues>,
        owner: Brush,
        brush: Brush,
    ) -> Option<bool> {
        if text.is_empty()
            || !root.clone_text_transform().is_empty()
            || !simple_ascii(text)
            || !matches!(
                root.get_inherited_text().text_emphasis_style,
                style::values::computed::TextEmphasisStyle::None
            )
        {
            return None;
        }
        let (old, Some(span)) = source.plain_text()? else {
            return None;
        };
        if source.text != text
            || source.break_language.is_some()
            || !Arc::ptr_eq(&source.root.0, span)
        {
            return None;
        }
        if !Arc::ptr_eq(&source.root.0, root)
            && !self
                .compatible
                .as_ref()
                .is_some_and(|(a, b)| Arc::ptr_eq(a, &source.root.0) && Arc::ptr_eq(b, root))
        {
            if !Ops::matches_style(&source.root.0, root, source.root.1) {
                return None;
            }
            self.compatible = Some((source.root.0.clone(), root.clone()));
        }
        let same_nodes = source.root.1 == owner && old == brush;
        let exact = same_nodes && Arc::ptr_eq(&source.root.0, root);
        if !same_nodes && !source.update_brushes(layout, old, brush, owner) {
            return None;
        }
        if !exact {
            source.root = (root.clone(), owner);
            source.items[0] = Op::Span(root.clone(), brush, TextSource::Element);
            if !same_nodes {
                source.finish();
            }
        }
        Some(exact)
    }
}

impl InlineContext {
    pub(crate) fn source_text(&self) -> &str {
        &self.ops.text
    }

    pub(crate) fn rebind_text(
        &mut self,
        styles: &mut SimpleStyles,
        text: &str,
        root: &Arc<ComputedValues>,
        owner: Brush,
        brush: Brush,
    ) -> bool {
        styles
            .bind(&mut self.ops, &mut self.layout, text, root, owner, brush)
            .is_some()
    }

    pub(crate) fn direct_text_node(&self) -> Option<NodeId> {
        let (brush, _) = self.ops.plain_text()?;
        Some(node_of_brush(brush))
    }

    /// Records what `items` push to Parley and shapes it, or takes the
    /// shaped text of an equal record from `shaped`.
    pub(crate) fn build(
        tree: &mut LayoutTree,
        dom: &Dom,
        styles: &StyleEngine,
        container: BoxId,
        items: impl IntoIterator<Item = InlineItem> + AsRef<[InlineItem]>,
        mut shaped: Option<&mut ShapedCache>,
    ) -> Self {
        let root_style = tree.boxes[container].style.clone();
        let root_node = tree.boxes[container]
            .node
            .or_else(|| {
                tree.boxes[container]
                    .parent
                    .and_then(|p| tree.boxes[p].node)
            })
            .unwrap_or_else(|| dom.document());
        let first = styles.pseudo_style(root_node, catpaw_style::Pseudo::FirstLetter);
        if let Some(cache) = shaped.as_deref_mut()
            && let [InlineItem::Text(node)] = items.as_ref()
            && first.is_none()
            && !tree.ruby.contains_key(node)
            && dom.parent_element(*node) == Some(root_node)
            && let Some(style) = styles.primary_style(root_node)
            && Arc::ptr_eq(&style, &root_style)
            && let Some(text) = dom.node(*node).as_text()
            && let Some(found) =
                cache.take_simple(text, &root_style, brush_for(root_node), brush_for(*node))
        {
            tree.inline_styles.insert(*node, style);
            tree.reused.kept_records += 1;
            return found;
        }
        let mut inline_styles = std::mem::take(&mut tree.inline_styles);
        let mut boxes = Vec::new();
        let mut state = Pusher {
            fonts: &tree.fonts,
            dom,
            styles,
            inline_styles: &mut inline_styles,
            first_letters: &mut tree.first_letters,
            first,
            boxes: &mut boxes,
            ruby: &tree.ruby,
            ops: Ops::new(root_style.clone(), brush_for(root_node)),
            raise: Some(0.),
            transform: root_style.clone_text_transform(),
            ws: ws_mode(&root_style),
            prev_space: true,
            pending_space: false,
            space_source: None,
        };
        for item in items {
            state.push_item(item);
        }
        let mut ops = state.ops;
        // A closing edge can flush a pending collapsible space, but it
        // must not make that space visible at the end of a line.
        if state.prev_space && ops.text.ends_with(' ') {
            // A whitespace-only source that never got flushed has a
            // zero-length span. The first run ending at the final byte
            // owns it, and an atomic item may follow that run.
            let end = ops.text.len();
            if let Some(index) = ops
                .items
                .iter()
                .position(|op| matches!(op, Op::Text(n) if *n == end))
                && !ops.items[index + 1..]
                    .iter()
                    .any(|op| matches!(op, Op::InlineBox(_)))
            {
                ops.text.pop();
                for op in &mut ops.items[index..] {
                    if let Op::Text(limit) = op {
                        *limit = ops.text.len();
                    }
                }
            }
        }
        tree.inline_styles = inline_styles;
        // The atomic boxes go into the record as the elements they are.
        let mut atomic = boxes.iter().map(|b| tree.boxes[*b].node);
        for op in &mut ops.items {
            if let Op::InlineBox(node) = op {
                *node = atomic.next().flatten();
            }
        }
        // CJK characters can share a code point but require different
        // regional glyphs. Preserve paragraph language on non-ASCII runs
        // without walking ancestors on the common ASCII path.
        if !ops.text.is_ascii() {
            let mut subtags = catpaw_dom::language::language(dom, root_node, false)
                .unwrap_or_default()
                .split('-');
            let primary = subtags.next().unwrap_or_default();
            if primary.eq_ignore_ascii_case("ja") {
                ops.break_language = Some("ja");
            } else if primary.eq_ignore_ascii_case("ko") {
                ops.break_language = Some("ko");
            } else if primary.eq_ignore_ascii_case("zh") {
                let mut traditional = false;
                for part in subtags {
                    if part.eq_ignore_ascii_case("Hans") {
                        traditional = false;
                        break;
                    }
                    if part.eq_ignore_ascii_case("Hant") {
                        traditional = true;
                        break;
                    }
                    if ["TW", "HK", "MO"]
                        .iter()
                        .any(|v| part.eq_ignore_ascii_case(v))
                    {
                        traditional = true;
                    }
                }
                ops.break_language = Some(if traditional { "zh-Hant" } else { "zh" });
            }
        }
        ops.finish();
        if let Some((found, exact)) = shaped.and_then(|cache| cache.take(&ops)) {
            let mut layout = found.layout;
            // The same elements, in new boxes.
            for (inline_box, id) in layout
                .inline_boxes_mut()
                .iter_mut()
                .filter(|b| b.id != 0)
                .zip(&boxes)
            {
                inline_box.id = slotmap::Key::data(id).as_ffi();
            }
            return Self {
                layout,
                text: found.text,
                boxes,
                height: found.height,
                ops,
                reused_from: Some(found.from),
                requires_layout: !exact,
                line_inputs: found.line_inputs,
                flow_input: None,
                kept_lines: found.line_inputs.is_some(),
            };
        }
        let mut fonts = tree.fonts.lock().unwrap_or_else(|e| e.into_inner());
        let (layout, text) = ops.shape(&mut fonts, &boxes);
        Self {
            layout,
            text,
            boxes,
            height: 0.0,
            ops,
            reused_from: None,
            requires_layout: false,
            line_inputs: None,
            flow_input: None,
            kept_lines: false,
        }
    }
}

struct Pusher<'a> {
    fonts: &'a std::sync::Mutex<Fonts>,
    ruby: &'a HashMap<NodeId, crate::RubyNote>,
    dom: &'a Dom,
    styles: &'a StyleEngine,
    /// The boxes made so far: an element in here met inside an inline
    /// element is an atomic box to place on the line.
    inline_styles: &'a mut NodeTable<Arc<ComputedValues>>,
    first_letters: &'a mut NodeTable<Arc<ComputedValues>>,
    first: Option<Arc<ComputedValues>>,
    boxes: &'a mut Vec<BoxId>,
    /// What is pushed to Parley.
    ops: Ops,
    raise: Option<f32>,
    transform: TextTransform,
    ws: Ws,
    /// The text so far ends in white space (or nothing yet): collapsible
    /// white space coming next is dropped.
    prev_space: bool,
    /// Delay trailing white space until a following visible item confirms
    /// that it survives. Keep the source run for styling and DOM ranges.
    pending_space: bool,
    space_source: Option<(usize, usize)>,
}

/// How a run of text treats its white space.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ws {
    /// Runs of white space become one space; leading ones go.
    Collapse,
    /// `pre-line`: like `Collapse`, but newlines stay and break lines.
    PreserveBreaks,
    /// `pre`, `pre-wrap`, `break-spaces`: as written.
    Preserve,
}

fn ws_mode(style: &ComputedValues) -> Ws {
    match style.clone_white_space_collapse() {
        StyloWhiteSpaceCollapse::Collapse => Ws::Collapse,
        StyloWhiteSpaceCollapse::PreserveBreaks => Ws::PreserveBreaks,
        _ => Ws::Preserve,
    }
}

fn is_collapsible(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

fn inline_edges(style: &ComputedValues, basis: Option<f32>) -> (f32, f32) {
    use taffy::{CoreStyle, ResolveOrZero};
    let s = stylo_taffy::TaffyStyloStyle(style, stylo_taffy::Axes::of(style), false, None, None);
    let edges = s.margin().resolve_or_zero(basis, crate::resolve_calc_value)
        + s.padding()
            .resolve_or_zero(basis, crate::resolve_calc_value)
        + s.border().resolve_or_zero(basis, crate::resolve_calc_value);
    if style.writing_mode.is_bidi_ltr() {
        (edges.left, edges.right)
    } else {
        (edges.right, edges.left)
    }
}

impl InlineContext {
    pub(crate) fn resolve_edges(&mut self, basis: Option<f32>) {
        let mut edges = self
            .layout
            .inline_boxes_mut()
            .iter_mut()
            .filter(|b| b.id == 0);
        if let Some(first) = edges.next() {
            let widths = self.ops.items.iter().filter_map(|op| match op {
                Op::RubySpace(w) => Some(*w),
                Op::Edge(style, start) => {
                    let (a, b) = inline_edges(style, basis);
                    Some(if *start { a } else { b })
                }
                _ => None,
            });
            for (edge, width) in std::iter::once(first).chain(edges).zip(widths) {
                // Percentages can change when the containing block changes,
                // even if a paragraph's available line width stays constant.
                if edge.width.to_bits() != width.to_bits() {
                    self.line_inputs = None;
                    self.flow_input = None;
                    self.kept_lines = false;
                    edge.width = width;
                }
            }
        }
    }
}

/// CSS Writing Modes §2.2 maps inline boundaries to paired UAX #9
/// controls. Keep these under the element brush so they never become
/// characters in the child text node's DOM range.
fn bidi_controls(style: &ComputedValues) -> (&'static str, &'static str) {
    use style::computed_values::unicode_bidi::T::*;
    let ltr = style.writing_mode.is_bidi_ltr();
    match style.clone_unicode_bidi() {
        Normal => ("", ""),
        Embed => (if ltr { "\u{202A}" } else { "\u{202B}" }, "\u{202C}"),
        BidiOverride => (if ltr { "\u{202D}" } else { "\u{202E}" }, "\u{202C}"),
        Isolate => (if ltr { "\u{2066}" } else { "\u{2067}" }, "\u{2069}"),
        IsolateOverride => (
            if ltr {
                "\u{2068}\u{202D}"
            } else {
                "\u{2068}\u{202E}"
            },
            "\u{202C}\u{2069}",
        ),
        Plaintext => ("\u{2068}", "\u{2069}"),
    }
}

impl Pusher<'_> {
    /// Text top/bottom align the content edges of this font and its
    /// parent's, independently of any excess line height or shifted siblings.
    fn alignment_raise(&mut self, node: NodeId, style: &ComputedValues) -> f32 {
        use style::values::specified::box_::AlignmentBaseline as Align;
        let align = style.clone_alignment_baseline();
        if align == Align::Baseline {
            return 0.;
        }
        let parent = self
            .dom
            .parent_element(node)
            .and_then(|id| self.inline_styles.get(id))
            .unwrap_or(&self.ops.root.0);
        let metrics = |fonts: &mut Fonts, computed: &ComputedValues| {
            let font = computed.get_font();
            let size = font.font_size.used_size.0.px();
            catpaw_style::fonts::first_metrics(fonts, font, size).unwrap_or(
                catpaw_text::FontMetrics {
                    ascent: size * 0.8,
                    descent: size * 0.2,
                    ..Default::default()
                },
            )
        };
        let mut fonts = self.fonts.lock().unwrap_or_else(|e| e.into_inner());
        let outer = metrics(&mut fonts, parent);
        let inner = metrics(&mut fonts, style);
        let raise = match align {
            Align::TextTop => outer.ascent - inner.ascent,
            Align::TextBottom => inner.descent - outer.descent,
            Align::Middle => {
                let x = outer
                    .x_height
                    .unwrap_or_else(|| parent.get_font().font_size.used_size.0.px() * 0.5);
                (x - inner.ascent + inner.descent) * 0.5
            }
            _ => 0.,
        };
        self.ops
            .shifts
            .get_or_insert_with(Default::default)
            .insert(node, raise);
        raise
    }

    fn push_item(&mut self, item: InlineItem) {
        match item {
            InlineItem::Text(node) => {
                if let Some(raise) = self.raise
                    && raise != 0.
                {
                    self.ops
                        .shifts
                        .get_or_insert_with(Default::default)
                        .insert(node, raise);
                }
                let dom = self.dom;
                let mut text = dom.node(node).as_text().unwrap_or_default();
                if self.first.is_some() && !text.chars().all(is_collapsible) {
                    text = self.initial_letter(node, text);
                    if text.is_empty() {
                        return;
                    }
                }
                let annotation = self.ruby.get(&node);
                self.ops.annotated |= annotation.is_some();
                let gap = annotation.map_or(0., |note| note.gap);
                if gap > 0. {
                    self.flush_space();
                    self.ops.items.push(Op::RubySpace(gap));
                }
                let style = text_style_of_text(self.dom, self.styles, node);
                let brush = brush_for(node);
                match style {
                    Some(style) => {
                        if !matches!(
                            style.get_inherited_text().text_emphasis_style,
                            style::values::computed::TextEmphasisStyle::None
                        ) {
                            let under = LayoutTree::emphasis_under(
                                self.dom,
                                node,
                                &style,
                                self.ops.root.0.writing_mode.is_vertical(),
                            );
                            self.ops.annotated = true;
                            self.ops.emphasis_under.insert(node, under);
                        }
                        self.inline_styles.insert(node, style.clone());
                        self.ops.push_span(&style, brush);
                        self.push_text(text);
                        self.ops.pop();
                    }
                    None => {
                        self.ops.push_brush_span(brush);
                        self.push_text(text);
                        self.ops.pop();
                    }
                }
                if gap > 0. {
                    self.ops.items.push(Op::RubySpace(gap));
                }
            }
            InlineItem::Element {
                node,
                style,
                children,
                first,
                last,
            } => {
                self.inline_styles.insert(node, style.clone());
                let parent_raise = self.raise;
                let alignment = self.alignment_raise(node, &style);
                if let Some(parent) = parent_raise {
                    let above = parent + alignment;
                    use style::values::generics::box_::{
                        BaselineShift as Shift, BaselineShiftKeyword as K,
                    };
                    self.raise = match style.clone_baseline_shift() {
                        Shift::Length(v) => Some(
                            above
                                + v.resolve(style::values::computed::Length::new(
                                    crate::construct::line_height_px(&style),
                                ))
                                .px(),
                        ),
                        Shift::Keyword(K::Super) => {
                            Some(above + style.get_font().font_size.used_size.0.px() * 0.34)
                        }
                        Shift::Keyword(K::Sub) => {
                            Some(above - style.get_font().font_size.used_size.0.px() * 0.2)
                        }
                        // Line-edge-aligned subtrees position independently.
                        _ => None,
                    };
                }
                let outer_transform = self.transform;
                let outer_ws = self.ws;
                self.transform = style.clone_text_transform();
                self.ws = ws_mode(&style);
                let (open, close) = bidi_controls(&style);
                let boundary = (!open.is_empty()).then(|| {
                    let start = (
                        self.ops.items.len(),
                        self.ops.text.len(),
                        self.pending_space,
                        self.space_source,
                    );
                    self.flush_space();
                    start
                });
                self.ops.push_span(&style, brush_for(node));
                if !open.is_empty() {
                    self.ops.push_text(open);
                }
                let start = inline_edges(&style, Some(0.));
                let probe = inline_edges(&style, Some(100.));
                if first && (start.0 != 0. || probe.0 != 0.) {
                    self.flush_space();
                    self.ops.items.push(Op::Edge(style.clone(), true));
                }
                if self.dom.is_html_element(node, "br") {
                    self.first = None;
                    // A forced break: spaces before it are dropped, as are
                    // those after it.
                    self.pending_space = false;
                    self.space_source = None;
                    self.ops.push_text("\n");
                    let clear = stylo_taffy::convert::clear(style.clone_clear());
                    if clear != taffy::Clear::None {
                        self.ops.clear_breaks.push((self.ops.text.len(), clear));
                    }
                    self.prev_space = true;
                } else if self.dom.is_html_element(node, "wbr") {
                    self.ops.push_text("\u{200B}");
                } else {
                    for child in children {
                        self.push_item(child);
                    }
                }
                if last && (start.1 != 0. || probe.1 != 0.) {
                    self.flush_space();
                    self.ops.items.push(Op::Edge(style.clone(), false));
                }
                if let Some((ops, bytes, space, source)) = boundary {
                    // An empty directional span cannot create a line box.
                    // Restore any pending collapsible space outside it.
                    if self.ops.text.len() == bytes + usize::from(space) + open.len()
                        && !self.ops.items[ops..]
                            .iter()
                            .any(|op| matches!(op, Op::InlineBox(_) | Op::Edge(..)))
                    {
                        self.ops.items.truncate(ops);
                        self.ops.text.truncate(bytes);
                        self.pending_space = space;
                        self.space_source = source;
                        if let Some((i, boundary)) = source
                            && i < ops
                        {
                            self.ops.items[i] = Op::Text(boundary);
                        }
                    } else {
                        self.ops.push_text(close);
                        self.ops.pop();
                    }
                } else {
                    self.ops.pop();
                }
                self.raise = parent_raise;
                self.transform = outer_transform;
                self.ws = outer_ws;
            }
            InlineItem::Atomic(id) => {
                self.first = None;
                self.flush_space();
                self.prev_space = false;
                self.boxes.push(id);
                // Which element it is, is filled in when the record is done.
                self.ops.push_inline_box(None);
            }
            InlineItem::Pseudo(text) => self.push_pseudo(text),
        }
    }

    fn initial_letter<'b>(&mut self, node: NodeId, text: &'b str) -> &'b str {
        use icu_properties::{CodePointMapData, props::GeneralCategory as G};
        let Some(style) = self.first.take() else {
            return text;
        };
        let start = text.trim_start_matches(is_collapsible);
        if start.is_empty() {
            self.first = Some(style);
            return text;
        }
        let prefix = text.len() - start.len();
        if prefix > 0 {
            self.push_text(&text[..prefix]);
        }
        let map = CodePointMapData::<G>::new();
        let mut found = false;
        let mut boundary = 0;
        let segments = icu_segmenter::GraphemeClusterSegmenter::new();
        for end in segments.segment_str(start).skip(1) {
            let Some(ch) = start[boundary..end].chars().next() else {
                break;
            };
            let punctuation = matches!(
                map.get(ch),
                G::OpenPunctuation
                    | G::ClosePunctuation
                    | G::InitialPunctuation
                    | G::FinalPunctuation
                    | G::OtherPunctuation
            );
            if !punctuation {
                if found || ch.is_whitespace() {
                    break;
                }
                found = true;
            }
            boundary = end;
        }
        if boundary == 0 {
            return start;
        }
        let original = brush_for(node);
        let brush = Brush {
            node: original.node & !GENERATION,
        };
        self.first_letters.insert(node, style.clone());
        self.ops.push_span(&style, brush);
        let old = self.transform;
        self.transform = style.clone_text_transform();
        self.push_text(&start[..boundary]);
        self.transform = old;
        self.ops.pop();
        &start[boundary..]
    }

    fn push_pseudo(&mut self, pseudo: PseudoText) {
        if !self.inline_styles.contains_key(pseudo.owner) {
            self.inline_styles
                .insert(pseudo.owner, pseudo.style.clone());
        }
        let outer_transform = self.transform;
        let outer_ws = self.ws;
        self.transform = pseudo.style.clone_text_transform();
        self.ws = ws_mode(&pseudo.style);
        self.ops.items.push(Op::Span(
            pseudo.style.clone(),
            brush_for(pseudo.owner),
            pseudo.source,
        ));
        let tail = self.initial_letter(pseudo.owner, &pseudo.text);
        self.push_text(tail);
        self.ops.pop();
        self.transform = outer_transform;
        self.ws = outer_ws;
    }

    /// Pushes a text node's characters with the white space the
    /// `white-space-collapse` of its element leaves.
    fn push_text(&mut self, text: &str) {
        let transformed = transform_text(text, self.transform);
        if transformed.is_empty() {
            return;
        }
        match self.ws {
            Ws::Preserve => {
                self.flush_space();
                self.ops.push_text(&transformed);
                self.prev_space = transformed.ends_with('\n');
            }
            Ws::Collapse | Ws::PreserveBreaks => {
                if self.pending_space {
                    match transformed
                        .chars()
                        .find(|&c| !is_collapsible(c) || self.ws == Ws::PreserveBreaks && c == '\n')
                    {
                        Some('\n') => {
                            self.pending_space = false;
                            self.space_source = None;
                        }
                        Some(_) => self.flush_space(),
                        None => return,
                    }
                }
                // Written straight into the record.
                let start = self.ops.text.len();
                let out = &mut self.ops.text;
                for c in transformed.chars() {
                    if self.ws == Ws::PreserveBreaks && c == '\n' {
                        self.pending_space = false;
                        out.push('\n');
                        self.prev_space = true;
                    } else if is_collapsible(c) {
                        if !self.prev_space {
                            self.pending_space = true;
                            self.prev_space = true;
                        }
                    } else {
                        if self.pending_space {
                            out.push(' ');
                            self.pending_space = false;
                        }
                        out.push(c);
                        self.prev_space = false;
                    }
                }
                self.ops.end_text(start);
                if self.pending_space {
                    let end = self.ops.text.len();
                    if end == start {
                        // A whitespace-only node can own the surviving space.
                        self.ops.items.push(Op::Text(end));
                    }
                    self.space_source = Some((self.ops.items.len() - 1, end));
                }
            }
        }
    }

    /// Extend the originating span, even after intervening span boundaries.
    fn flush_space(&mut self) {
        if self.pending_space {
            self.pending_space = false;
            if let Some((index, end)) = self.space_source.take()
                && self.ops.text.len() == end
                && let Some(Op::Text(limit)) = self.ops.items.get_mut(index)
            {
                self.ops.text.push(' ');
                *limit = end + 1;
            } else {
                self.ops.push_text(" ");
            }
        }
    }
}

/// The style a text node is shaped with: its parent element's.
fn text_style_of_text(
    dom: &Dom,
    styles: &StyleEngine,
    node: NodeId,
) -> Option<Arc<ComputedValues>> {
    let parent = dom.parent_element(node)?;
    styles.primary_style(parent)
}

fn transform_text(text: &str, transform: TextTransform) -> Cow<'_, str> {
    if transform.contains(TextTransform::UPPERCASE) {
        Cow::Owned(text.to_uppercase())
    } else if transform.contains(TextTransform::LOWERCASE) {
        Cow::Owned(text.to_lowercase())
    } else if transform.contains(TextTransform::CAPITALIZE) {
        let mut out = String::with_capacity(text.len());
        let mut at_word_start = true;
        for c in text.chars() {
            if at_word_start && c.is_alphanumeric() {
                out.extend(c.to_uppercase());
            } else {
                out.push(c);
            }
            at_word_start = c.is_whitespace() || c == '-' || c == '\u{A0}';
        }
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

fn generic_family(generic: GenericFontFamily) -> GenericFamily {
    match generic {
        GenericFontFamily::Serif => GenericFamily::Serif,
        GenericFontFamily::Monospace => GenericFamily::Monospace,
        GenericFontFamily::Cursive => GenericFamily::Cursive,
        GenericFontFamily::Fantasy => GenericFamily::Fantasy,
        GenericFontFamily::SystemUi => GenericFamily::SystemUi,
        GenericFontFamily::SansSerif | GenericFontFamily::None => GenericFamily::SansSerif,
    }
}

/// Text in the font of `style` as a form control shows it (a field's
/// value, a button's label): shaped on one line, or broken into lines
/// `wrap` CSS pixels wide.
pub fn shape_control_text(
    style: &ComputedValues,
    text: &str,
    wrap: Option<f32>,
) -> parley::Layout<Brush> {
    shape_label(style, text, wrap, catpaw_text::shared_fonts())
}

pub(crate) fn shape_label(
    style: &ComputedValues,
    text: &str,
    wrap: Option<f32>,
    fonts: std::sync::Arc<std::sync::Mutex<Fonts>>,
) -> parley::Layout<Brush> {
    shape_sized_label(style, text, wrap, fonts, None)
}

pub(crate) fn shape_sized_label(
    style: &ComputedValues,
    text: &str,
    wrap: Option<f32>,
    fonts: std::sync::Arc<std::sync::Mutex<Fonts>>,
    annotation_scale: Option<f32>,
) -> parley::Layout<Brush> {
    let mut fonts = fonts.lock().unwrap_or_else(|e| e.into_inner());
    let Fonts { font_cx, layout_cx } = &mut *fonts;
    let mut root = text_style(style, Brush::default());
    if let Some(factor) = annotation_scale {
        root.font_size *= factor;
        root.line_height = LineHeight::FontSizeRelative(1.);
    }
    if wrap.is_none() {
        root.text_wrap_mode = TextWrapMode::NoWrap;
    }
    let mut builder = layout_cx.tree_builder(font_cx, 1.0, true, &root);
    builder.set_white_space_mode(WhiteSpaceCollapse::Preserve);
    builder.push_text(text);
    let (mut layout, _) = builder.build();
    layout.break_all_lines(wrap);
    layout.align(
        parley::Alignment::Start,
        parley::AlignmentOptions::default(),
    );
    layout
}

// Resolve CSS switches into OpenType tags at the boundary shared by line
// layout, controls and label measurement. Browser defaults have no list.
// Explicit low-level settings come last and win for a repeated tag.
fn font_features(
    font: &style::properties::style_structs::Font,
    vertical: bool,
) -> FontFeatures<'static> {
    use parley::setting::{FontFeature, Tag};
    use style::computed_values::{
        font_kerning::T as Kerning, font_variant_caps::T as Caps,
        font_variant_position::T as Position,
    };
    use style::values::computed::font::{
        FontVariantEastAsian as East, FontVariantLigatures as Lig, FontVariantNumeric as Num,
    };
    let lig = font.font_variant_ligatures;
    let digits = font.font_variant_numeric;
    let eastern = font.font_variant_east_asian;
    if font.font_kerning == Kerning::Auto
        && font.font_variant_caps == Caps::Normal
        && font.font_variant_position == Position::Normal
        && lig.is_empty()
        && digits.is_empty()
        && eastern.is_empty()
        && font.font_feature_settings.0.is_empty()
    {
        return FontFeatures::empty();
    }
    let mut list = Vec::new();
    let mut set = |tag: &[u8; 4], value| list.push(FontFeature::new(Tag::new(tag), value));
    let kern = if vertical { b"vkrn" } else { b"kern" };
    match font.font_kerning {
        Kerning::Normal => set(kern, 1),
        Kerning::None => set(kern, 0),
        _ => {}
    }
    if !lig.is_empty() {
        for (tag, on, off) in [
            (b"liga", Lig::COMMON_LIGATURES, Lig::NO_COMMON_LIGATURES),
            (b"clig", Lig::COMMON_LIGATURES, Lig::NO_COMMON_LIGATURES),
            (
                b"dlig",
                Lig::DISCRETIONARY_LIGATURES,
                Lig::NO_DISCRETIONARY_LIGATURES,
            ),
            (
                b"hlig",
                Lig::HISTORICAL_LIGATURES,
                Lig::NO_HISTORICAL_LIGATURES,
            ),
            (b"calt", Lig::CONTEXTUAL, Lig::NO_CONTEXTUAL),
        ] {
            if lig.intersects(off | Lig::NONE) {
                set(tag, 0);
            } else if lig.contains(on) {
                set(tag, 1);
            }
        }
    }
    match font.font_variant_caps {
        Caps::SmallCaps => set(b"smcp", 1),
        Caps::AllSmallCaps => {
            set(b"smcp", 1);
            set(b"c2sc", 1);
        }
        Caps::PetiteCaps => set(b"pcap", 1),
        Caps::AllPetiteCaps => {
            set(b"pcap", 1);
            set(b"c2pc", 1);
        }
        Caps::Unicase => set(b"unic", 1),
        Caps::TitlingCaps => set(b"titl", 1),
        _ => {}
    }
    match font.font_variant_position {
        Position::Sub => set(b"subs", 1),
        Position::Super => set(b"sups", 1),
        _ => {}
    }
    if !digits.is_empty() {
        for (tag, bit) in [
            (b"lnum", Num::LINING_NUMS),
            (b"onum", Num::OLDSTYLE_NUMS),
            (b"pnum", Num::PROPORTIONAL_NUMS),
            (b"tnum", Num::TABULAR_NUMS),
            (b"frac", Num::DIAGONAL_FRACTIONS),
            (b"afrc", Num::STACKED_FRACTIONS),
            (b"ordn", Num::ORDINAL),
            (b"zero", Num::SLASHED_ZERO),
        ] {
            if digits.contains(bit) {
                set(tag, 1);
            }
        }
    }
    if !eastern.is_empty() {
        for (tag, bit) in [
            (b"jp78", East::JIS78),
            (b"jp83", East::JIS83),
            (b"jp90", East::JIS90),
            (b"jp04", East::JIS04),
            (b"smpl", East::SIMPLIFIED),
            (b"trad", East::TRADITIONAL),
            (b"fwid", East::FULL_WIDTH),
            (b"pwid", East::PROPORTIONAL_WIDTH),
            (b"ruby", East::RUBY),
        ] {
            if eastern.contains(bit) {
                set(tag, 1);
            }
        }
    }
    for option in font.font_feature_settings.0.iter() {
        set(
            &option.tag.0.to_be_bytes(),
            u16::try_from(option.value).unwrap_or(u16::MAX),
        );
    }
    list.reverse();
    list.sort_by_key(|f| f.tag);
    list.dedup_by_key(|f| f.tag);
    FontFeatures::List(Cow::Owned(list))
}

fn font_axes(font: &style::properties::style_structs::Font) -> FontVariations<'static> {
    use parley::setting::{FontVariation, Tag};
    if font.font_variation_settings.0.is_empty() {
        return FontVariations::List(Cow::Borrowed(&[]));
    }
    let mut settings = font
        .font_variation_settings
        .0
        .iter()
        .rev()
        .map(|v| FontVariation::new(Tag::new(&v.tag.0.to_be_bytes()), v.value))
        .collect::<Vec<_>>();
    settings.sort_by_key(|f| f.tag);
    settings.dedup_by_key(|f| f.tag);
    FontVariations::List(Cow::Owned(settings))
}

/// The Parley style of text with these computed values.
pub(crate) fn text_style(
    style: &ComputedValues,
    brush: Brush,
) -> TextStyle<'static, 'static, Brush> {
    use style::values::computed::font::LineHeight as StyloLineHeight;
    let font = style.get_font();
    let text = style.get_inherited_text();
    let font_size = font.font_size.used_size.0.px();
    let mut families = font
        .font_family
        .families
        .list
        .iter()
        .map(|family| match family {
            SingleFontFamily::FamilyName(name) => {
                let name: &str = &name.name;
                if matches!(name, "-apple-system" | "BlinkMacSystemFont") {
                    FontFamilyName::Generic(GenericFamily::SystemUi)
                } else {
                    FontFamilyName::Named(Cow::Owned(
                        catpaw_style::fonts::family_key(name).to_string(),
                    ))
                }
            }
            SingleFontFamily::Generic(generic) => FontFamilyName::Generic(generic_family(*generic)),
        });
    let family = if families.len() == 1 {
        FontFamily::Single(families.next().expect("one font family"))
    } else {
        FontFamily::List(Cow::Owned(families.collect()))
    };
    let line_height = match font.line_height {
        StyloLineHeight::Normal => LineHeight::MetricsRelative(1.0),
        StyloLineHeight::Number(n) => LineHeight::FontSizeRelative(n.0),
        StyloLineHeight::Length(l) => LineHeight::Absolute(l.0.px()),
    };
    let letter_spacing = text
        .letter_spacing
        .0
        .resolve(style::values::computed::Length::new(font_size))
        .px();
    let word_spacing = text
        .word_spacing
        .resolve(style::values::computed::Length::new(font_size))
        .px();
    let attributes = catpaw_style::fonts::query_attributes(font);
    let word_break = match text.word_break {
        StyloWordBreak::Normal => WordBreak::Normal,
        StyloWordBreak::BreakAll => WordBreak::BreakAll,
        StyloWordBreak::KeepAll => WordBreak::KeepAll,
    };
    let overflow_wrap = match text.overflow_wrap {
        StyloOverflowWrap::Normal => OverflowWrap::Normal,
        StyloOverflowWrap::BreakWord => OverflowWrap::BreakWord,
        StyloOverflowWrap::Anywhere => OverflowWrap::Anywhere,
    };
    let text_wrap_mode = match text.text_wrap_mode {
        StyloTextWrapMode::Wrap => TextWrapMode::Wrap,
        StyloTextWrapMode::Nowrap => TextWrapMode::NoWrap,
    };
    TextStyle {
        font_family: family,
        font_size,
        font_width: attributes.width,
        font_style: attributes.style,
        font_weight: attributes.weight,
        font_variations: font_axes(font),
        font_features: font_features(font, style.writing_mode.is_vertical()),
        text_spacing_trim: {
            use parley::TextSpacingTrim as P;
            use style::computed_values::text_spacing_trim::T;
            match text.text_spacing_trim {
                T::SpaceAll => P::SpaceAll,
                T::TrimAll => P::TrimAll,
                T::TrimStart => P::TrimStart,
                T::TrimBoth => P::TrimBoth,
                T::SpaceFirst => P::SpaceFirst,
                T::Normal | T::Auto => P::Normal,
            }
        },
        language_override: font.font_language_override.0,
        auto_optical_size: font.font_optical_sizing
            == style::computed_values::font_optical_sizing::T::Auto,
        locale: None,
        brush,
        line_height,
        word_spacing,
        letter_spacing,
        word_break,
        overflow_wrap,
        text_wrap_mode,
        ..TextStyle::default()
    }
}
