//! Layout for CatPaw: a box tree built from the arena DOM and Stylo's
//! computed styles, laid out by Taffy (block, flex, grid) and Parley
//! (inline formatting contexts), and the geometry questions the page asks
//! of it (`getBoundingClientRect`, `offsetWidth`, scroll sizes, hit tests).
//!
//! Layout is lazy: the page builds a tree when something observes geometry,
//! and builds it again when the document changed in a way that shows. The
//! tree keeps the computed styles it was built with, so it stays valid
//! after the style engine moves on. A tree built again takes from the last
//! one what did not change ([`LayoutTree::rebuild`]): shaping text is most
//! of the cost of a layout, and the subtrees laid out on their own keep
//! their layout.
//!
//! Structure follows Blitz's layout (MIT OR Apache-2.0), with the box tree
//! kept apart from the DOM.

pub mod anchor;
mod construct;
mod containment;
pub use containment::ContainmentState;
pub use tree::ColumnFragment;
mod anchor_position;
mod block_geometry;
pub use block_geometry::BlockGeometry;
mod flow_blocks;
#[cfg(test)]
mod flow_tests;
mod flow_text;
pub mod gaps;
mod generated;
mod inline;
mod motion;
mod nested_text;
use catpaw_dom::NodeTable;
pub mod projection;
mod query;
mod reuse;
pub mod snap;
pub mod svg;
mod tree;

use std::collections::HashMap;
use std::sync::{Arc as StdArc, Mutex};

use catpaw_dom::{Dom, NodeId};
use catpaw_style::StyleEngine;
use catpaw_text::Fonts;
use catpaw_text::parley;
use slotmap::{SecondaryMap, SlotMap, new_key_type};
use style::properties::ComputedValues;
use style::servo_arc::Arc;

pub use construct::is_replaced;
pub use inline::shape_control_text;
pub use query::{HitTarget, ScrollMetrics};

new_key_type! {
    /// A box in a [`LayoutTree`].
    pub struct BoxId;
}

impl BoxId {
    fn to_taffy(self) -> taffy::NodeId {
        taffy::NodeId::from(slotmap::Key::data(&self).as_ffi())
    }

    fn from_taffy(id: taffy::NodeId) -> Self {
        slotmap::KeyData::from_ffi(u64::from(id)).into()
    }
}

/// A rectangle in CSS pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The smallest rectangle holding both.
    pub fn union(&self, other: &Rect) -> Rect {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Rect {
            x,
            y,
            width: self.right().max(other.right()) - x,
            height: self.bottom().max(other.bottom()) - y,
        }
    }

    pub fn translate(&self, dx: f32, dy: f32) -> Rect {
        Rect {
            x: self.x + dx,
            y: self.y + dy,
            ..*self
        }
    }
}

/// What a box is laid out as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoxKind {
    /// A block container whose children are block-level boxes.
    Block,
    /// A block container whose children are inline-level: text and inline
    /// boxes shaped by Parley.
    InlineRoot,
    Flex,
    Grid,
    /// A leaf sized by what it shows (an image, an iframe, a form control).
    Replaced,
}

/// How an element is positioned, for hoisting and hit-testing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Positioning {
    Static,
    Relative,
    Absolute,
    Fixed,
}

/// What a replaced element is sized by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intrinsic {
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// Width over height, when the element has one.
    pub ratio: Option<f32>,
    /// The size used when nothing else decides one.
    pub default_width: f32,
    pub default_height: f32,
}

/// One box of the tree.
pub struct LayoutBox {
    /// The element that generated the box; `None` for an anonymous box.
    pub node: Option<NodeId>,
    pub kind: BoxKind,
    pub style: Arc<ComputedValues>,
    pub positioning: Positioning,
    pub(crate) children: Vec<BoxId>,
    pub(crate) parent: Option<BoxId>,
    /// Position and size from Taffy, relative to the parent's border box.
    pub(crate) layout: taffy::Layout,
    pub(crate) cache: taffy::Cache,
    pub(crate) inline: Option<inline::InlineContext>,
    pub(crate) intrinsic: Intrinsic,
    /// Leaf controls have intrinsic sizes but use normal inset stretching
    /// when absolutely positioned. Images and canvas retain natural sizes.
    pub(crate) positioned_control: bool,
    /// HTML cell/column spans. A row span of zero reaches the end of the row group.
    pub(crate) spans: (u16, u16),
    /// Document coordinates of the border box, filled after layout.
    pub(crate) origin: (f32, f32),
    /// Displacement of the in-flow children assigned by table alignment.
    pub(crate) cell_offset: f32,
    /// Logical line index assigned by the parent's final flex layout.
    pub(crate) flex_line: usize,
    /// First child is the rendered legend of this fieldset.
    pub(crate) has_legend: bool,
    /// What the box and its subtree are laid out from, hashed: the same
    /// in two trees means the same layout for the same inputs.
    pub(crate) fingerprint: u64,
    /// The layout (and Taffy's cache) of the box and its subtree were
    /// carried over from the last tree, for the inputs they had there.
    pub(crate) transplanted: bool,
}

/// The size of the viewport the tree is laid out in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f32,
    pub height: f32,
}

/// Everything a layout is built from.
pub struct BuildInput<'a> {
    pub dom: &'a Dom,
    pub styles: &'a StyleEngine,
    /// Intrinsic decoded image size, independent of CSS and HTML overrides.
    pub image_size: &'a dyn Fn(NodeId) -> Option<(u32, u32)>,
    pub fonts: &'a StdArc<Mutex<Fonts>>,
    pub viewport: Viewport,
    /// Scroll positions of scroll containers, by element.
    pub window_scroll: (f32, f32),
    pub scroll_offsets: &'a HashMap<NodeId, (f32, f32)>,
}

/// A single winning collapsed border, relative to its table.
pub struct TableEdge {
    pub rect: Rect,
    pub source: BoxId,
    /// Top, right, bottom or left, in clockwise order.
    pub side: usize,
}

/// A pronunciation or other annotation associated with one ruby base.
struct RubyNote {
    node: NodeId,
    style: Arc<ComputedValues>,
    under: bool,
    gap: f32,
}

/// A laid-out box tree.
pub struct LayoutTree {
    containment: ContainmentState,
    skipping: HashMap<NodeId, bool>,
    auto_candidates: Vec<BoxId>,
    size_candidates: Vec<BoxId>,
    /// Active containing block axes while Taffy is measuring the tree.
    axes: stylo_taffy::Axes,
    pub(crate) boxes: SlotMap<BoxId, LayoutBox>,
    pub(crate) root: Option<BoxId>,
    /// A body whose overflow is used by the viewport.
    propagated_body: Option<BoxId>,
    /// Boxes positioned against the initial containing block: absolutely
    /// positioned ones without a positioned ancestor, and fixed ones. They
    /// are not children of the root box.
    pub(crate) oof_root: Vec<BoxId>,
    /// A viewport-positioned box can still be part of a nested paint
    /// group. Its layout parent and coordinates remain unchanged.
    pub(crate) viewport_layers: HashMap<BoxId, Vec<BoxId>>,
    /// Order-modified traversal ranks for promoted stacking descendants.
    paint_ranks: SecondaryMap<BoxId, u64>,
    pub(crate) top_layer: Vec<BoxId>,
    backdrop_owners: HashMap<BoxId, NodeId>,
    perspective_parents: HashMap<BoxId, BoxId>,
    /// Track positions retained only for grid containers. Layout cache
    /// hits can reuse the data without copying every line or name.
    grid_tracks: HashMap<BoxId, StdArc<taffy::DetailedGridInfo<style::Atom>>>,
    collapsed: HashMap<BoxId, taffy::Rect<f32>>,
    table_edges: HashMap<BoxId, Vec<TableEdge>>,
    column_fragments: HashMap<BoxId, Vec<ColumnFragment>>,
    /// Grid gutters consumed by column breaks, indexed by preceding track.
    suppressed_row_gaps: HashMap<BoxId, Vec<bool>>,
    hidden_anchors: std::collections::HashSet<BoxId>,
    remembered_positions: HashMap<NodeId, anchor_position::Choice>,
    pending_positions: HashMap<NodeId, anchor_position::Choice>,
    area_insets: HashMap<BoxId, [f32; 4]>,
    graphics: HashMap<NodeId, svg::Graphic>,
    svg_generation: u64,
    clip_text: HashMap<NodeId, Vec<kurbo::BezPath>>,
    ruby: HashMap<NodeId, RubyNote>,
    transformed_branches: std::collections::HashSet<BoxId>,
    needs_backdrop: bool,
    has_text_trim: bool,
    /// The principal box of each element that has one.
    pub(crate) node_box: NodeTable<BoxId>,
    /// The inline formatting context each inline element and text node
    /// takes part in.
    pub(crate) inline_owner: NodeTable<BoxId>,
    /// In-flow blocks can split an inline element across formatting contexts.
    pub(crate) split_inlines: HashMap<NodeId, Vec<BoxId>>,
    /// The computed style each inline element and text node was shaped
    /// with (a text node's is its parent's), for painting.
    pub(crate) inline_styles: NodeTable<Arc<ComputedValues>>,
    pub(crate) first_letters: NodeTable<Arc<ComputedValues>>,
    pub(crate) generated: generated::Generated,
    pub(crate) viewport: Viewport,
    pub(crate) fonts: StdArc<Mutex<Fonts>>,
    palettes: Vec<Arc<style::stylesheets::FontPaletteValuesRule>>,
    pub(crate) window_scroll: (f32, f32),
    snap_containers: Vec<BoxId>,
    pub(crate) scroll_offsets: HashMap<NodeId, (f32, f32)>,
    /// What was taken from the last tree (see [`LayoutTree::reused`]).
    pub(crate) reused: Reused,
    /// Structural cache keys are needed only when comparing two box
    /// trees. Multiple in-place edits can invalidate them together.
    fingerprints_current: bool,
    /// Short text runs from one removal batch, eligible for the next
    /// insertion into the same container. Never retains detached boxes.
    removed_text: Option<(BoxId, Box<inline::ShapedCache>)>,
    previous_heights: Option<Box<flow_text::HeightLayout>>,
}

/// What a tree built with [`LayoutTree::rebuild`] took from the last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reused {
    /// Inline formatting contexts that kept their shaped text.
    pub shaped: usize,
    /// Inline formatting contexts that were shaped.
    pub reshaped: usize,
    /// Inline contexts that reused their previous line positions.
    pub kept_lines: usize,
    /// Complete plain text records reused without rebuilding their runs.
    pub kept_records: usize,
    /// Boxes whose layout was carried over and kept.
    pub laid_out: usize,
}

impl LayoutTree {
    /// Resolve a palette against the resource that was actually selected
    /// by the shaper, including document-specific font family aliases.
    pub fn font_palette_rule(
        &self,
        font: &parley::FontData,
        choice: &style::values::specified::FontPalette,
    ) -> Option<&style::stylesheets::FontPaletteValuesRule> {
        use catpaw_text::fontique::SourceKind;
        use style_traits::ToCss;
        if self.palettes.is_empty() {
            return None;
        }
        let name = choice.to_css_string();
        let mut fonts = self.fonts.lock().unwrap_or_else(|e| e.into_inner());
        for rule in &self.palettes {
            if rule.name.to_css_string() != name {
                continue;
            }
            for family in &rule.family_names {
                let Some(info) = fonts
                    .font_cx
                    .collection
                    .family_by_name(catpaw_style::fonts::family_key(&family.name))
                else {
                    continue;
                };
                if info.fonts().iter().any(|face| {
                    face.index() == font.index
                        && matches!(&face.source().kind,
                       SourceKind::Memory(blob) if blob.id()==font.data.id())
                }) {
                    return Some(rule);
                }
            }
        }
        None
    }

    pub fn has_collapsed_border(&self, id: BoxId) -> bool {
        self.collapsed.contains_key(&id)
    }

    pub fn is_collapsed_table(&self, id: BoxId) -> bool {
        self.table_edges.contains_key(&id)
    }

    pub fn table_edges(&self, id: BoxId) -> &[TableEdge] {
        self.table_edges.get(&id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Builds and lays out the tree for the document.
    pub fn build(input: BuildInput<'_>) -> Self {
        Self::build_reusing(input, None, HashMap::new(), Default::default())
    }

    /// Builds and lays out the tree for the document as it is now, taking
    /// from `previous`, the tree of the same document before it changed,
    /// what did not change: the shaped text of inline formatting contexts,
    /// and the layout of the subtrees that are laid out on their own
    /// (flex and grid items, atomic inline boxes, positioned boxes) for
    /// the inputs they had then.
    pub fn rebuild(mut previous: LayoutTree, input: BuildInput<'_>) -> Self {
        let placements = std::mem::take(&mut previous.remembered_positions);
        let reuse = (previous.viewport == input.viewport).then(|| reuse::Reuse::new(previous));
        Self::build_reusing(input, reuse, placements, Default::default())
    }

    /// Reuse is only valid when the same contents and the same measured
    /// intrinsic dimensions participate in both trees.
    pub fn build_with_containment(
        input: BuildInput<'_>,
        previous: Option<Self>,
        state: &ContainmentState,
    ) -> Self {
        let Some(mut previous) = previous else {
            return Self::build_reusing(input, None, HashMap::new(), state.clone());
        };
        let placements = std::mem::take(&mut previous.remembered_positions);
        let reuse = (previous.viewport == input.viewport && previous.containment == *state)
            .then(|| reuse::Reuse::new(previous));
        Self::build_reusing(input, reuse, placements, state.clone())
    }

    fn build_reusing(
        input: BuildInput<'_>,
        mut reuse: Option<reuse::Reuse>,
        remembered_positions: HashMap<NodeId, anchor_position::Choice>,
        containment: ContainmentState,
    ) -> Self {
        let mut tree = Self {
            containment,
            skipping: Default::default(),
            auto_candidates: Vec::new(),
            size_candidates: Vec::new(),
            axes: stylo_taffy::Axes::Horizontal,
            // A replacement often has the same number of boxes. Cap the
            // reservation so a single large document cannot dictate capacity.
            boxes: SlotMap::with_capacity_and_key(
                reuse.as_ref().map_or(0, |r| r.box_count().min(4096)),
            ),
            root: None,
            propagated_body: None,
            oof_root: Vec::new(),
            viewport_layers: HashMap::new(),
            paint_ranks: SecondaryMap::new(),
            top_layer: Vec::new(),
            backdrop_owners: HashMap::new(),
            perspective_parents: HashMap::new(),
            grid_tracks: HashMap::new(),
            collapsed: HashMap::new(),
            table_edges: HashMap::new(),
            column_fragments: HashMap::new(),
            suppressed_row_gaps: HashMap::new(),
            hidden_anchors: Default::default(),
            remembered_positions,
            pending_positions: HashMap::new(),
            area_insets: HashMap::new(),
            graphics: HashMap::new(),
            svg_generation: 0,
            clip_text: HashMap::new(),
            ruby: HashMap::new(),
            transformed_branches: Default::default(),
            needs_backdrop: false,
            has_text_trim: false,
            node_box: NodeTable::default(),
            inline_owner: NodeTable::default(),
            split_inlines: HashMap::new(),
            inline_styles: NodeTable::default(),
            first_letters: NodeTable::default(),
            generated: generated::Generated::default(),
            viewport: input.viewport,
            fonts: input.fonts.clone(),
            palettes: input.styles.font_palette_rules(),
            window_scroll: input.window_scroll,
            scroll_offsets: input.scroll_offsets.clone(),
            snap_containers: Vec::new(),
            reused: Reused::default(),
            fingerprints_current: false,
            removed_text: None,
            previous_heights: None,
        };
        construct::build(
            &mut tree,
            input.dom,
            input.styles,
            reuse.as_mut().map(|r| &mut r.shaped),
        );
        let mut anchor_positions = false;
        for (id, b) in &mut tree.boxes {
            if b.node.is_some() {
                if b.style.clone_content_visibility()
                    == style::values::computed::ContentVisibility::Auto
                {
                    tree.auto_candidates.push(id);
                }
                if containment::auto(b.style.clone_contain_intrinsic_width())
                    || containment::auto(b.style.clone_contain_intrinsic_height())
                {
                    tree.size_candidates.push(id);
                }
            }
            // Projection follows the flat element tree. Absolute positioning
            // and anonymous boxes can change layout parents independently.
            if !matches!(
                b.style.clone_perspective(),
                style::values::computed::Perspective::None
            ) && let Some(el) = b.node
            {
                for child in input.dom.rendered_children(el) {
                    if let Some(&box_id) = tree.node_box.get(child)
                        && !tree.top_layer.contains(&box_id)
                    {
                        tree.perspective_parents.insert(box_id, id);
                    }
                }
            }
            anchor_positions |= anchor_position::has_references(b);
            if b.style.get_box().scroll_snap_type.strictness
                != style::values::computed::ScrollSnapStrictness::None
                && b.node.is_some()
            {
                tree.snap_containers.push(id);
            }
            tree.has_text_trim |= !b.style.clone_text_box_trim().is_empty();
            tree.needs_backdrop |=
                b.style.clone_mix_blend_mode() != style::computed_values::mix_blend_mode::T::Normal;
            if b.kind == BoxKind::Replaced
                && let Some(el) = b.node
                && (input.dom.is_html_element(el, "img") || input.dom.is_html_element(el, "video"))
                && let Some((w, h)) = (input.image_size)(el)
                && w > 0
                && h > 0
            {
                let size = &mut b.intrinsic;
                size.width = Some(w as f32);
                size.height = Some(h as f32);
                size.default_width = w as f32;
                size.default_height = h as f32;
                size.ratio = Some(w as f32 / h as f32);
            }
        }
        let vertical = tree
            .boxes
            .values()
            .any(|b| b.style.writing_mode.is_vertical());
        // Stored layouts below vertical ancestors are in physical coordinates.
        // Reuse shaping, but never transpose an already converted subtree.
        if let Some(reuse) = reuse
            && !vertical
        {
            reuse.transplant(&mut tree);
        }
        tree::perform_layout(&mut tree);
        tree::layout_root_oof(&mut tree);
        tree.expand_fragments();
        if vertical {
            tree::place_physical(&mut tree);
        }
        query::place(&mut tree);
        if !tree.oof_root.is_empty()
            || tree.boxes.values().any(|b| {
                b.positioning == Positioning::Absolute
                    && (b.style.clone_left().is_auto() && b.style.clone_right().is_auto()
                        || b.style.clone_top().is_auto() && b.style.clone_bottom().is_auto())
            })
        {
            tree.position_auto_insets(input.dom);
            query::place(&mut tree);
        }
        if anchor_positions {
            tree.resolve_position_anchors(input.dom, input.styles);
        }
        // Skip ordinary subtrees during transformed scroll extent queries.
        // Mark at most one path through each layout box.
        for (id, b) in &tree.boxes {
            if !query::transformed(&b.style) {
                continue;
            }
            let mut node = Some(id);
            while let Some(key) = node {
                if !tree.transformed_branches.insert(key) {
                    break;
                }
                node = tree.boxes[key].parent;
            }
        }
        tree.collect_graphics(input.dom, input.styles);
        reuse::count_reused(&mut tree);
        tree
    }

    /// A transformed element and its descendants establish a local
    /// coordinate space for otherwise viewport-fixed backgrounds.
    pub fn inside_transform(&self, id: BoxId) -> bool {
        if self.transformed_branches.is_empty() {
            return false;
        }
        let mut next = Some(id);
        while let Some(node) = next {
            let b = &self.boxes[node];
            if query::transformed(&b.style) {
                return true;
            }
            next = b.parent;
        }
        false
    }

    /// What this tree took from the last one, when it was rebuilt.
    pub fn reused(&self) -> Reused {
        self.reused
    }

    /// CSS Grid resolved values use actual track sizes, including implicit
    /// tracks. For a non-grid element the computed declaration is retained.
    pub fn used_grid_tracks(&self, id: BoxId, columns: bool) -> Option<String> {
        use style::values::generics::grid::GenericGridTemplateComponent as Template;
        let style = self.get(id).style.get_position();
        let template = if columns {
            &style.grid_template_columns
        } else {
            &style.grid_template_rows
        };
        if matches!(template, Template::Subgrid(_) | Template::Masonry) {
            return None;
        }
        let info = self.grid_tracks.get(&id)?;
        let tracks = if columns { &info.columns } else { &info.rows };
        Some(tracks.to_track_list_string())
    }

    /// Shape control text with the fonts loaded by this document.
    pub fn control_text(
        &self,
        style: &ComputedValues,
        text: &str,
        wrap: Option<f32>,
    ) -> parley::Layout<catpaw_text::Brush> {
        inline::shape_label(style, text, wrap, self.fonts.clone())
    }

    /// Horizontal auto placement follows the language of the surrounding
    /// text. In vertical modes the physical side is independent of line flow.
    pub fn emphasis_under(dom: &Dom, node: NodeId, style: &ComputedValues, vertical: bool) -> bool {
        use style::values::computed::TextEmphasisPosition as Position;
        let pos = style.get_inherited_text().text_emphasis_position;
        if vertical {
            pos.contains(Position::LEFT)
        } else if pos.contains(Position::AUTO) {
            dom.parent_element(node)
                .and_then(|n| catpaw_dom::language::language(dom, n, false))
                .is_some_and(|lang| {
                    lang.split('-')
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
                })
        } else {
            pos.contains(Position::UNDER)
        }
    }

    /// The first character of a shaped cluster determines default emphasis.
    /// Keep punctuation that Unicode treats as a symbol for text decoration.
    pub fn emphasis_on_cluster(&self, id: BoxId, range: std::ops::Range<usize>) -> bool {
        use icu_properties::{CodePointMapData, props::GeneralCategory as G};
        let Some(text) = self.boxes[id]
            .inline
            .as_ref()
            .and_then(|c| c.text.get(range))
        else {
            return false;
        };
        let Some(ch) = text.chars().next() else {
            return false;
        };
        if matches!(
            ch,
            '#' | '%'
                | '&'
                | '@'
                | '§'
                | '¶'
                | '‰'
                | '‱'
                | '٪'
                | '؉'
                | '؊'
                | '⁊'
                | '⁋'
                | '⁓'
                | '〽'
                | '＃'
                | '％'
                | '＆'
                | '＠'
                | '﹟'
                | '﹪'
                | '﹠'
                | '﹫'
        ) {
            return true;
        }
        let map = CodePointMapData::<G>::new();
        match map.get(ch) {
            G::SpaceSeparator | G::ParagraphSeparator | G::LineSeparator => {
                text.chars().skip(1).any(|c| {
                    matches!(
                        map.get(c),
                        G::NonspacingMark | G::SpacingMark | G::EnclosingMark
                    )
                })
            }
            G::Control
            | G::Format
            | G::Unassigned
            | G::OpenPunctuation
            | G::ClosePunctuation
            | G::OtherPunctuation
            | G::InitialPunctuation
            | G::FinalPunctuation
            | G::DashPunctuation
            | G::ConnectorPunctuation => false,
            _ => true,
        }
    }

    /// Shape annotation text with the document's loaded font faces. Ruby
    /// uses its own computed size and emphasis uses half the base em.
    pub fn annotation_text(
        &self,
        style: &ComputedValues,
        text: &str,
        mark: bool,
    ) -> parley::Layout<catpaw_text::Brush> {
        inline::shape_sized_label(
            style,
            text,
            None,
            self.fonts.clone(),
            Some(if mark { 0.5 } else { 1.0 }),
        )
    }

    pub fn ruby_text(&self, base: NodeId) -> Option<(NodeId, &ComputedValues, bool)> {
        self.ruby
            .get(&base)
            .map(|note| (note.node, &*note.style, note.under))
    }

    /// Return a position relative to the inline root. Ruby geometry
    /// queries and painting must use the same baseline and logical axes.
    pub fn annotation_rect(
        &self,
        id: BoxId,
        line: &parley::layout::LineMetrics,
        run: &parley::layout::GlyphRun<'_, catpaw_text::Brush>,
        label: &parley::Layout<catpaw_text::Brush>,
        center: f32,
        under: bool,
    ) -> Rect {
        let size = run.run().font_size();
        let metrics = run.run().metrics();
        let mode = self.get(id).style.writing_mode;
        let (w, h) = (label.width(), label.height());
        let (x, y) = if mode.is_vertical() {
            let midpoint = (line.block_min_coord + line.block_max_coord) * 0.5;
            let column = if mode.is_vertical_rl() {
                self.content_box(id).width - midpoint
            } else {
                midpoint
            };
            let side = if under {
                column - size * 0.5 - w
            } else {
                column + size * 0.5
            };
            let along = if mode.is_sideways_lr() {
                self.content_box(id).height - center
            } else {
                center
            };
            (side, along - h * 0.5)
        } else {
            let side = if under {
                run.baseline() + metrics.descent
            } else {
                run.baseline() - metrics.ascent - h
            };
            (center - w * 0.5, side)
        };
        Rect::new(x, y, w, h)
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub fn root(&self) -> Option<BoxId> {
        self.root
    }

    pub fn layout_parent(&self, id: BoxId) -> Option<BoxId> {
        self.boxes[id].parent
    }

    /// The block formatting an inline fragment, if it has no principal box.
    pub fn inline_container(&self, node: NodeId) -> Option<BoxId> {
        self.inline_owner.get(node).copied()
    }

    pub fn get(&self, id: BoxId) -> &LayoutBox {
        &self.boxes[id]
    }

    pub fn children(&self, id: BoxId) -> &[BoxId] {
        &self.boxes[id].children
    }

    /// The principal box of an element, if it generates one.
    pub fn box_of(&self, node: NodeId) -> Option<BoxId> {
        self.node_box.get(node).copied()
    }

    /// Whether any layer blends with the root backdrop.
    pub fn needs_transparent_backdrop(&self) -> bool {
        self.needs_backdrop
    }

    /// The boxes positioned against the viewport, in stacking order.
    pub fn viewport_positioned(&self) -> &[BoxId] {
        &self.oof_root
    }

    /// The shaped lines of an inline root.
    pub fn inline_layout(&self, id: BoxId) -> Option<&parley::Layout<catpaw_text::Brush>> {
        self.boxes[id].inline.as_ref().map(|c| &c.layout)
    }

    /// Resolve the opaque ID embedded in a positioned Parley inline box.
    pub fn inline_child(&self, key: u64) -> Option<BoxId> {
        let id = BoxId::from_taffy(taffy::NodeId::from(key));
        self.boxes.contains_key(id).then_some(id)
    }

    /// The style a text run's node was shaped with.
    pub fn inline_style(&self, node: NodeId) -> Option<&Arc<ComputedValues>> {
        self.inline_styles.get(node)
    }

    /// A synthetic initial letter is a separate run owned by the same text
    /// node. Only the brush's style changes, never the DOM or accessibility tree.
    pub fn glyph_style(&self, brush: catpaw_text::Brush) -> Option<&Arc<ComputedValues>> {
        let node = inline::node_of_brush(brush);
        if inline::is_initial(brush) {
            self.first_letters.get(node)
        } else {
            self.inline_style(node)
        }
    }

    /// Paint style of a generated run, distinct from its originating
    /// element even when both share one inline formatting context.
    pub fn generated_style(
        &self,
        brush: catpaw_text::Brush,
        source: u8,
    ) -> Option<&Arc<ComputedValues>> {
        use inline::TextSource;
        let after = if source == TextSource::After as u8 {
            true
        } else if source == TextSource::Before as u8 {
            false
        } else {
            return None;
        };
        self.generated.style(inline::node_of_brush(brush), after)
    }

    /// The node a run's brush names.
    pub fn node_of_brush(brush: catpaw_text::Brush) -> NodeId {
        inline::node_of_brush(brush)
    }

    /// The number of boxes in the tree.
    pub fn outside_marker(&self, id: BoxId) -> Option<parley::Layout<catpaw_text::Brush>> {
        let b = &self.boxes[id];
        let text = self.generated.markers.get(&b.node?)?;
        if b.style.clone_list_style_position()
            != style::computed_values::list_style_position::T::Outside
        {
            return None;
        }
        Some(inline::shape_label(
            &b.style,
            text,
            None,
            self.fonts.clone(),
        ))
    }

    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }
}

/// `calc()` values Taffy hands back for resolution.
pub(crate) fn resolve_calc_value(calc_ptr: *const (), parent_size: f32) -> f32 {
    use style::values::computed::CSSPixelLength;
    use style::values::computed::length_percentage::CalcLengthPercentage;
    // SAFETY: Taffy passes back the pointer `stylo_taffy` gave it for a
    // `calc()` length, which lives in the box's computed values for as long
    // as the box does.
    let calc = unsafe { &*(calc_ptr as *const CalcLengthPercentage) };
    calc.resolve(CSSPixelLength::new(parent_size)).px()
}
