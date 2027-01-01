//! Box tree construction: which elements generate boxes, how inline and
//! block children mix (anonymous blocks), where out-of-flow boxes attach,
//! and what replaced elements are sized by.

use catpaw_dom::{Dom, NodeId, NodeKind};
use catpaw_style::{Pseudo, StyleEngine};
use markup5ever::ns;
use style::computed_values::position::T as Position;
use style::properties::ComputedValues;
use style::servo_arc::Arc;
use style::values::computed::Display;
use style::values::specified::box_::{DisplayInside, DisplayOutside};

use crate::inline::{InlineContext, InlineItem, PseudoText, ShapedCache};
use crate::{BoxId, BoxKind, Intrinsic, LayoutBox, LayoutTree, Positioning};

/// Elements laid out as a leaf sized by their content rather than by their
/// children.
pub fn is_replaced(dom: &Dom, el: NodeId) -> bool {
    let Some(data) = dom.element(el) else {
        return false;
    };
    if *data.name.ns == *ns!(svg) {
        return &*data.name.local == "svg";
    }
    data.is_html()
        && matches!(
            &*data.name.local,
            "img"
                | "iframe"
                | "frame"
                | "video"
                | "audio"
                | "canvas"
                | "embed"
                | "object"
                | "input"
                | "select"
                | "textarea"
                | "meter"
                | "progress"
        )
}

/// Builds the boxes of the document. Inline contexts take their shaped
/// text from `shaped` where an equal one was shaped before.
pub(crate) fn build(
    tree: &mut LayoutTree,
    dom: &Dom,
    styles: &StyleEngine,
    shaped: Option<&mut ShapedCache>,
) {
    let Some(root) = dom.child_elements(dom.document()).next() else {
        return;
    };
    let Some(mut style) = styles.primary_style(root) else {
        return;
    };
    // The principal flow follows the first rendered body. Clone only
    // the layout root so computed styles, logical sides and inheritance
    // are left untouched. Containment prevents propagation.
    let allows = |s: &ComputedValues| {
        s.clone_contain().is_empty()
            && s.clone_container_type().is_empty()
            && s.clone_content_visibility() == style::values::computed::ContentVisibility::Visible
    };
    if dom.is_html_element(root, "html")
        && allows(&style)
        && let Some(body) = dom
            .child_elements(root)
            .filter(|&el| dom.is_html_element(el, "body"))
            .filter_map(|el| styles.primary_style(el))
            .find(|s| !s.get_box().display.is_none())
        && body.writing_mode != style.writing_mode
        && allows(&body)
    {
        let used = Arc::make_mut(&mut style);
        used.writing_mode = body.writing_mode;
        let inherited = used.mutate_inherited_box();
        inherited.set_direction(body.clone_direction());
        inherited.set_writing_mode(body.clone_writing_mode());
        inherited.set_text_orientation(body.clone_text_orientation());
    }
    tree.generated = crate::generated::Generated::collect(dom, styles, root);
    let mut builder = Builder {
        tree,
        dom,
        styles,
        shaped,
    };
    let root_box = builder.make_box(root, style, None);
    builder.tree.root = Some(root_box);
    builder.fill(root_box, root);
    if dom.is_html_element(root, "html")
        && allows(&builder.tree.boxes[root_box].style)
        && builder.tree.clip_axes(root_box) == (false, false)
    {
        builder.tree.propagated_body = dom
            .child_elements(root)
            .find(|&n| dom.is_html_element(n, "body"))
            .and_then(|n| builder.tree.box_of(n))
            .filter(|&id| allows(&builder.tree.boxes[id].style));
    }
    if !builder.tree.paint_ranks.is_empty() {
        // A descendant promoted to the enclosing stacking context keeps
        // its flex/grid item's order. Ordinary positioned siblings use
        // creation order, as they are attached after the in-flow boxes.
        // Positioned descendants can be attached to an ancestor for
        // sizing. Retain their actual parent in this traversal only.
        let mut attach = std::collections::HashMap::<BoxId, Vec<BoxId>>::new();
        let mut moved = std::collections::HashSet::new();
        for (id, b) in &builder.tree.boxes {
            if matches!(b.positioning, Positioning::Absolute | Positioning::Fixed)
                && let Some(parent) = b
                    .node
                    .and_then(|n| dom.parent_element(n))
                    .and_then(|n| builder.tree.box_of(n))
                && Some(parent) != b.parent
                && parent != id
            {
                attach.entry(parent).or_default().push(id);
                moved.insert(id);
            }
        }
        let mut next = 0;
        let mut todo = vec![root_box];
        while let Some(node) = todo.pop() {
            let layout = &builder.tree.boxes[node];
            let ordered = builder.tree.paint_ranks.get(node).is_some();
            next += 1;
            builder.tree.paint_ranks.insert(node, next);
            let mut children = layout.children.clone();
            if !moved.is_empty() {
                children.retain(|child| !moved.contains(child));
            }
            if let Some(extras) = attach.remove(&node) {
                children.extend(extras);
            }
            if !ordered
                && children.iter().any(|c| {
                    matches!(
                        builder.tree.boxes[*c].positioning,
                        Positioning::Absolute | Positioning::Fixed
                    )
                })
            {
                children.sort_by_key(|id| u64::from(id.to_taffy()));
            } else if ordered {
                children.sort_by_key(|id| {
                    let child = &builder.tree.boxes[*id];
                    (
                        if child.node.is_none()
                            || matches!(
                                child.positioning,
                                Positioning::Fixed | Positioning::Absolute
                            )
                        {
                            0
                        } else {
                            child.style.clone_order()
                        },
                        u64::from(id.to_taffy()),
                    )
                });
            }
            todo.extend(children.into_iter().rev());
        }
    }

    // A backdrop is a sibling immediately below its originating element.
    // Use the ordinary viewport layout path for authored insets and sizes.
    for &(el, _) in dom.top_layer() {
        let Some(origin) = builder.tree.box_of(el) else {
            continue;
        };
        if let Some(style) = styles.backdrop_style(dom, el)
            && !style.get_box().display.is_none()
        {
            let fixed = Builder::positioning(&style) == Positioning::Fixed;
            let id = builder.make_anonymous(root_box, style);
            let b = &mut builder.tree.boxes[id];
            b.parent = None;
            b.positioning = if fixed {
                Positioning::Fixed
            } else {
                Positioning::Absolute
            };
            builder.tree.oof_root.push(id);
            builder.tree.backdrop_owners.insert(id, el);
            builder.tree.top_layer.push(id);
        }
        builder.tree.top_layer.push(origin);
    }
}

/// Construct just one validated in-flow subtree. Use the same handling
/// of anonymous boxes, inline owners and line shaping as a full build.
pub(crate) fn append_block(
    tree: &mut LayoutTree,
    input: &crate::BuildInput<'_>,
    parent: BoxId,
    node: NodeId,
    style: Arc<ComputedValues>,
    shaped: Option<&mut ShapedCache>,
) -> BoxId {
    let mut builder = Builder {
        tree,
        dom: input.dom,
        styles: input.styles,
        shaped,
    };
    // The block-edit validator has already checked display and excluded
    // replaced elements. Avoid repeating the element and intrinsic checks.
    let id = builder.make_box_of_kind(node, style, Some(parent), BoxKind::Block);
    // block_edit already validated the primary style, absence of
    // pseudos, shadow roots and replacement content. Rebind a single
    // reusable text run without rebuilding an inline formatting context.
    let tree = &mut builder.tree;
    let style = &tree.boxes[id].style;
    if let Some(cache) = builder.shaped.as_deref_mut()
        && tree.generated.is_empty()
        && let Some(text) = input.dom.first_child(node)
        && input.dom.last_child(node) == Some(text)
        && !tree.ruby.contains_key(&text)
        && let Some(value) = input.dom.node(text).as_text()
        && let Some(context) = cache.take_simple(
            value,
            style,
            crate::inline::brush_for(node),
            crate::inline::brush_for(text),
        )
    {
        tree.inline_owner.insert(text, id);
        tree.inline_styles.insert(text, style.clone());
        tree.reused.kept_records += 1;
        let b = &mut tree.boxes[id];
        b.kind = BoxKind::InlineRoot;
        b.inline = Some(context);
        return id;
    }
    builder.fill(id, node);
    id
}

struct Builder<'a> {
    tree: &'a mut LayoutTree,
    dom: &'a Dom,
    styles: &'a StyleEngine,
    shaped: Option<&'a mut ShapedCache>,
}

/// A child of a block container, before anonymous boxes are made.
enum FlowItem {
    /// Inline-level content: text, an inline element, or an atomic box.
    Inline(InlineItem),
    /// A block-level box.
    Block(BoxId),
}

impl Builder<'_> {
    fn positioning(style: &ComputedValues) -> Positioning {
        match style.get_box().position {
            Position::Static => Positioning::Static,
            Position::Relative | Position::Sticky => Positioning::Relative,
            Position::Absolute => Positioning::Absolute,
            Position::Fixed => Positioning::Fixed,
        }
    }

    /// The kind of box an element's `display` and name call for.
    fn kind_for(&self, el: Option<NodeId>, display: Display) -> BoxKind {
        if let Some(el) = el
            && is_replaced(self.dom, el)
        {
            return BoxKind::Replaced;
        }
        match display.inside() {
            DisplayInside::Flex => BoxKind::Flex,
            DisplayInside::Grid => BoxKind::Grid,
            _ => BoxKind::Block,
        }
    }

    fn make_box(&mut self, el: NodeId, style: Arc<ComputedValues>, parent: Option<BoxId>) -> BoxId {
        let display = style.get_box().display;
        let kind = self.kind_for(Some(el), display);
        self.make_box_of_kind(el, style, parent, kind)
    }

    fn make_box_of_kind(
        &mut self,
        el: NodeId,
        style: Arc<ComputedValues>,
        parent: Option<BoxId>,
        kind: BoxKind,
    ) -> BoxId {
        let display = style.get_box().display;
        let positioning = Self::positioning(&style);
        let intrinsic = if kind == BoxKind::Replaced {
            intrinsic_size(self.dom, el, &style)
        } else {
            Intrinsic::default()
        };
        let id = self.tree.boxes.insert(LayoutBox {
            node: Some(el),
            kind,
            style,
            positioning,
            children: Vec::new(),
            parent,
            layout: taffy::Layout::new(),
            cache: taffy::Cache::new(),
            inline: None,
            intrinsic,
            positioned_control: kind == BoxKind::Replaced
                && matches!(positioning, Positioning::Absolute | Positioning::Fixed)
                && self.dom.element(el).is_some_and(|e| {
                    e.is_html()
                        && matches!(
                            &*e.name.local,
                            "input" | "select" | "textarea" | "meter" | "progress"
                        )
                }),
            spans: match display.inside() {
                DisplayInside::TableCell => (
                    self.dom
                        .attr(el, "colspan")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000) as u16,
                    self.dom
                        .attr(el, "rowspan")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(1)
                        .min(65534) as u16,
                ),
                DisplayInside::TableColumn | DisplayInside::TableColumnGroup => (
                    self.dom
                        .attr(el, "span")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000) as u16,
                    1,
                ),
                _ => (1, 1),
            },
            origin: (0.0, 0.0),
            fingerprint: 0,
            cell_offset: 0.,
            flex_line: 0,
            has_legend: false,
            transplanted: false,
        });
        self.tree.node_box.insert(el, id);
        id
    }

    fn make_anonymous(&mut self, parent: BoxId, style: Arc<ComputedValues>) -> BoxId {
        self.tree.boxes.insert(LayoutBox {
            node: None,
            kind: BoxKind::Block,
            style,
            positioning: Positioning::Static,
            children: Vec::new(),
            parent: Some(parent),
            layout: taffy::Layout::new(),
            cache: taffy::Cache::new(),
            inline: None,
            intrinsic: Intrinsic::default(),
            positioned_control: false,
            spans: (1, 1),
            origin: (0.0, 0.0),
            fingerprint: 0,
            cell_offset: 0.,
            flex_line: 0,
            has_legend: false,
            transplanted: false,
        })
    }

    /// Builds the children of `container`, the box of `el`.
    fn fill(&mut self, container: BoxId, el: NodeId) {
        let b = &self.tree.boxes[container];
        use style::values::computed::ContentVisibility;
        if b.kind == BoxKind::Replaced {
            return;
        }
        let visibility = b.style.clone_content_visibility();
        if (visibility == ContentVisibility::Hidden
            || visibility == ContentVisibility::Auto
                && self.tree.containment.auto_skipped.contains(&el))
            && !self.tree.containment.force.contains(&el)
        {
            self.tree
                .skipping
                .insert(el, visibility == ContentVisibility::Auto);
            return;
        }
        // A single text child needs neither a flow-item buffer nor
        // anonymous block / table fixup.
        if b.kind == BoxKind::Block
            && matches!(
                b.style.clone_display().inside(),
                DisplayInside::Flow | DisplayInside::FlowRoot
            )
            && self.tree.generated.is_empty()
            && let Some(text) = self.dom.first_child(el)
            && self.dom.last_child(el) == Some(text)
            && self.dom.node(text).as_text().is_some()
            && self
                .dom
                .element(el)
                .is_some_and(|e| e.shadow_root.is_none() && &*e.name.local != "slot")
        {
            self.make_inline_root(container, [InlineItem::Text(text)]);
            return;
        }
        let mut items = Vec::new();
        if let Some(text) = self.tree.generated.markers.get(&el)
            && self.tree.boxes[container].style.clone_list_style_position()
                == style::computed_values::list_style_position::T::Inside
        {
            items.push(FlowItem::Inline(InlineItem::Pseudo(PseudoText {
                owner: el,
                source: crate::inline::TextSource::Element,
                style: self.tree.boxes[container].style.clone(),
                text: text.clone(),
            })));
        }
        self.collect_pseudo(container, el, Pseudo::Before, &mut items);
        let dom = self.dom;
        for child in dom.iter_rendered_children(el) {
            self.collect(container, child, &mut items);
        }
        self.collect_pseudo(container, el, Pseudo::After, &mut items);
        if dom.is_html_element(el, "fieldset")
            && let Some(at) = items.iter().position(|item| {
                let FlowItem::Block(id) = item else {
                    return false;
                };
                let b = &self.tree.boxes[*id];
                b.node.is_some_and(|n| dom.is_html_element(n, "legend"))
                    && matches!(b.positioning, Positioning::Static | Positioning::Relative)
                    && !b.style.get_box().float.is_floating()
            })
        {
            let legend = items.remove(at);
            items.insert(0, legend);
            self.tree.boxes[container].has_legend = true;
        }
        self.attach(container, items);
    }

    /// A `::before` or `::after` with content: block-level ones (the
    /// clearfix `::after { display: table; clear: both }` above all) get
    /// a box of their own holding their text; inline ones join the line.
    fn collect_pseudo(
        &mut self,
        container: BoxId,
        el: NodeId,
        pseudo: Pseudo,
        items: &mut Vec<FlowItem>,
    ) {
        let Some(text) = self.pseudo_text(el, pseudo) else {
            return;
        };
        let display = text.style.get_box().display;
        // Table-internal pseudo-elements take part in the same
        // anonymous table fixup as their element counterparts.
        let table_part = matches!(
            display.outside(),
            DisplayOutside::InternalTable | DisplayOutside::TableCaption
        );
        let block_level = display.outside() == DisplayOutside::Block
            || table_part
            || matches!(
                self.tree.boxes[container].kind,
                BoxKind::Flex | BoxKind::Grid
            )
            || text.style.get_box().float.is_floating()
            || matches!(
                Self::positioning(&text.style),
                Positioning::Absolute | Positioning::Fixed
            );
        if !block_level {
            items.push(FlowItem::Inline(InlineItem::Pseudo(text)));
            return;
        }
        let positioning = Self::positioning(&text.style);
        let id = self.tree.boxes.insert(LayoutBox {
            node: None,
            kind: self.kind_for(None, display),
            style: text.style.clone(),
            positioning,
            children: Vec::new(),
            parent: Some(container),
            layout: taffy::Layout::new(),
            cache: taffy::Cache::new(),
            inline: None,
            intrinsic: Intrinsic::default(),
            positioned_control: false,
            spans: (1, 1),
            origin: (0.0, 0.0),
            fingerprint: 0,
            cell_offset: 0.,
            flex_line: 0,
            has_legend: false,
            transplanted: false,
        });
        let has_text = !text.text.trim().is_empty();
        if has_text {
            if table_part || display.inside() == DisplayInside::Table {
                self.attach(id, vec![FlowItem::Inline(InlineItem::Pseudo(text))]);
            } else {
                self.make_inline_root(id, vec![InlineItem::Pseudo(text)]);
            }
        }
        if matches!(positioning, Positioning::Absolute | Positioning::Fixed) {
            match self.containing_block(el, positioning) {
                Some(cb) => {
                    self.tree.boxes[id].parent = Some(cb);
                    // Fixed relative to this local containing block, not the viewport.
                    self.tree.boxes[id].positioning = Positioning::Absolute;
                    self.tree.boxes[cb].children.push(id);
                }
                None => {
                    self.tree.boxes[id].parent = self.tree.root;
                    self.tree.oof_root.push(id);
                }
            }
            return;
        }
        items.push(FlowItem::Block(id));
    }

    /// The text a `::before` or `::after` adds, if its `content` is text.
    fn pseudo_text(&self, el: NodeId, pseudo: Pseudo) -> Option<PseudoText> {
        let style = self.styles.pseudo_style(el, pseudo)?;
        if style.get_box().display.is_none() {
            return None;
        }
        let text = self.tree.generated.text(el, pseudo)?;
        Some(PseudoText {
            owner: el,
            source: if pseudo == Pseudo::After {
                crate::inline::TextSource::After
            } else {
                crate::inline::TextSource::Before
            },
            text,
            style,
        })
    }

    /// Sorts one DOM child of `container` into inline or block items.
    fn collect(&mut self, container: BoxId, child: NodeId, items: &mut Vec<FlowItem>) {
        match self.dom.kind(child) {
            NodeKind::Text(_) => {
                self.tree.inline_owner.insert(child, container);
                items.push(FlowItem::Inline(InlineItem::Text(child)));
            }
            NodeKind::Element(_) => {
                let Some(style) = self.styles.primary_style(child) else {
                    // Unstyled: inside a `display: none` subtree.
                    return;
                };
                let display = style.get_box().display;
                if display.is_none() {
                    return;
                }
                if display.is_contents() {
                    let dom = self.dom;
                    for grandchild in dom.iter_rendered_children(child) {
                        self.collect(container, grandchild, items);
                    }
                    return;
                }
                let positioning = Self::positioning(&style);
                if matches!(positioning, Positioning::Absolute | Positioning::Fixed) {
                    let id = self.make_box(child, style, None);
                    self.fill(id, child);
                    match self.containing_block(child, positioning) {
                        Some(cb) => {
                            self.tree.boxes[id].parent = Some(cb);
                            // Fixed relative to this local containing block, not the viewport.
                            self.tree.boxes[id].positioning = Positioning::Absolute;
                            self.tree.boxes[cb].children.push(id);
                        }
                        None => {
                            // Against the initial containing block (the
                            // viewport), laid out after the tree.
                            self.tree.boxes[id].parent = self.tree.root;
                            self.tree.oof_root.push(id);
                        }
                    }
                    return;
                }
                let floating = style.get_box().float.is_floating();
                if !floating
                    && display.outside() == DisplayOutside::Inline
                    && self.dom.is_html_element(child, "rt")
                    && self.dom.parent_element(child).is_some_and(|p| {
                        self.dom.is_html_element(p, "ruby") || self.dom.is_html_element(p, "rtc")
                    })
                {
                    // The annotation belongs to the preceding base, outside
                    // the advance of the paragraph. Ignore fallback parentheses
                    // and source formatting between the two.
                    let dom = self.dom;
                    let parent = dom.parent_element(child).unwrap();
                    let sibling = if dom.is_html_element(parent, "rtc") {
                        parent
                    } else {
                        child
                    };
                    let base =
                        std::iter::successors(dom.prev_sibling(sibling), |&n| dom.prev_sibling(n))
                            .find(|&n| {
                                !dom.is_html_element(n, "rp")
                                    && !dom.node(n).as_text().is_some_and(|t| t.trim().is_empty())
                            });
                    if let Some(base) = base.filter(|&n| !dom.is_html_element(n, "rt")) {
                        let text = if dom.node(base).as_text().is_some() {
                            Some(base)
                        } else {
                            dom.descendants(base).find(|&n| {
                                dom.node(n).as_text().is_some_and(|t| !t.trim().is_empty())
                            })
                        };
                        if let Some(text) = text {
                            use style::values::computed::RubyPosition;
                            let owner = self.styles.primary_style(parent);
                            let under = owner.as_ref().is_some_and(|s| {
                                matches!(
                                    s.get_inherited_text().ruby_position,
                                    RubyPosition::Under | RubyPosition::AlternateUnder
                                )
                            });
                            // Reserve the excess annotation advance on either
                            // side of its base. Adjacent annotations should
                            // not overlap just because their bases are short.
                            let gap = dom
                                .parent_element(text)
                                .and_then(|n| self.styles.primary_style(n))
                                .map_or(0., |s| {
                                    let base = self.tree.control_text(
                                        &s,
                                        dom.node(text).as_text().unwrap_or("").trim(),
                                        None,
                                    );
                                    let note = self.tree.annotation_text(
                                        &style,
                                        dom.text_content(child).trim(),
                                        false,
                                    );
                                    (note.width() - base.width()).max(0.) * 0.5
                                });
                            self.tree.inline_styles.insert(child, style.clone());
                            self.tree.ruby.insert(
                                text,
                                crate::RubyNote {
                                    node: child,
                                    style,
                                    under,
                                    gap,
                                },
                            );
                            return;
                        }
                    }
                }
                if display.outside() == DisplayOutside::Inline && !floating {
                    if display.inside() == DisplayInside::Flow && !is_replaced(self.dom, child) {
                        self.collect_inline(container, child, style, items);
                    } else {
                        let id = self.make_box(child, style, Some(container));
                        self.fill(id, child);
                        items.push(FlowItem::Inline(InlineItem::Atomic(id)));
                    }
                    return;
                }
                let id = self.make_box(child, style, Some(container));
                self.fill(id, child);
                items.push(FlowItem::Block(id));
            }
            _ => {}
        }
    }

    /// Layout and paint containment, transforms and filters establish
    /// containing blocks for fixed as well as absolutely positioned children.
    fn containing_block(&self, el: NodeId, positioning: Positioning) -> Option<BoxId> {
        if self.dom.top_layer().iter().any(|&(id, _)| id == el) {
            return None;
        }
        self.dom.ancestors(el).find_map(|ancestor| {
            let id = *self.tree.node_box.get(ancestor)?;
            let b = &self.tree.boxes[id];
            let position =
                positioning != Positioning::Fixed && b.positioning != Positioning::Static;
            (position || crate::query::establishes_containing_block(&b.style)).then_some(id)
        })
    }

    fn display_of(&self, item: &FlowItem) -> Option<Display> {
        match item {
            FlowItem::Block(id) | FlowItem::Inline(InlineItem::Atomic(id)) => {
                Some(self.tree.boxes[*id].style.clone_display())
            }
            _ => None,
        }
    }

    fn internal_table_item(&self, item: &FlowItem) -> bool {
        self.display_of(item).is_some_and(|d| {
            matches!(
                d.outside(),
                DisplayOutside::InternalTable | DisplayOutside::TableCaption
            )
        })
    }

    fn table_wrapper(&mut self, parent: BoxId, display: Display, items: Vec<FlowItem>) -> FlowItem {
        let parent_style = &self.tree.boxes[parent].style;
        let mut style = self.styles.anonymous_block_style(parent_style);
        Arc::make_mut(&mut style).mutate_box().set_display(display);
        let id = self.make_anonymous(parent, style);
        for item in &items {
            if let FlowItem::Block(child) = item {
                self.tree.boxes[*child].parent = Some(id);
            }
        }
        self.attach(id, items);
        FlowItem::Block(id)
    }

    /// CSS 2.2 section 17.2.1. Group consecutive improper children before
    /// splitting inline runs. This gives all inferred rows a shared grid
    /// while preserving actual cells as geometry and paint targets.
    fn table_fixup(&mut self, container: BoxId, mut items: Vec<FlowItem>) -> Vec<FlowItem> {
        use DisplayInside as D;
        let parent = self.tree.boxes[container].style.clone_display().inside();
        let wrapper = match parent {
            D::TableColumn => return Vec::new(),
            D::TableColumnGroup => {
                items.retain(|item| self.display_of(item) == Some(Display::TableColumn));
                return items;
            }
            D::Table | D::TableRowGroup | D::TableHeaderGroup | D::TableFooterGroup => {
                Display::TableRow
            }
            D::TableRow => Display::TableCell,
            _ if !items.iter().any(|item| self.internal_table_item(item)) => return items,
            _ => Display::Table,
        };
        let needs_wrapper = |this: &Self, item: &FlowItem| {
            let display = this.display_of(item);
            match parent {
                D::Table => !this.internal_table_item(item) || display == Some(Display::TableCell),
                D::TableRowGroup | D::TableHeaderGroup | D::TableFooterGroup => {
                    display != Some(Display::TableRow)
                }
                D::TableRow => display != Some(Display::TableCell),
                _ => this.internal_table_item(item),
            }
        };
        let mut children = Vec::new();
        let mut group = Vec::new();
        // Comments and DOM removals may leave several adjacent text nodes.
        // Treat the entire anonymous whitespace run as one sibling when
        // deciding whether it separates table boxes.
        let space = |item: &FlowItem| {
            let FlowItem::Inline(InlineItem::Text(node)) = item else {
                return false;
            };
            self.dom.node(*node).as_text().is_some_and(|text| {
                text.chars()
                    .all(|c| matches!(c, ' ' | '\n' | '\r' | '\t' | '\x0C'))
            })
        };
        let mut ignored = vec![false; items.len()];
        let mut index = 0;
        while index < items.len() {
            if !space(&items[index]) {
                index += 1;
                continue;
            }
            let start = index;
            while index < items.len() && space(&items[index]) {
                index += 1;
            }
            let table_container = wrapper != Display::Table;
            let before = if start == 0 {
                table_container
            } else {
                self.internal_table_item(&items[start - 1])
            };
            let after = if index == items.len() {
                table_container
            } else {
                self.internal_table_item(&items[index])
            };
            if before && after {
                ignored[start..index].fill(true);
            }
        }
        for (index, item) in items.into_iter().enumerate() {
            if ignored[index] {
                continue;
            }
            if needs_wrapper(self, &item) {
                group.push(item);
            } else {
                if !group.is_empty() {
                    children.push(self.table_wrapper(
                        container,
                        wrapper,
                        std::mem::take(&mut group),
                    ));
                }
                children.push(item);
            }
        }
        if !group.is_empty() {
            children.push(self.table_wrapper(container, wrapper, group));
        }
        children
    }

    /// Turns the items into the container's children: all inline makes the
    /// container an inline root; a mix wraps each run of inline items in an
    /// anonymous block.
    fn attach(&mut self, container: BoxId, items: Vec<FlowItem>) {
        let items = self.table_fixup(container, items);
        let kind = self.tree.boxes[container].kind;
        let has_block = items.iter().any(|i| matches!(i, FlowItem::Block(_)));
        let item_container = matches!(kind, BoxKind::Flex | BoxKind::Grid);
        if !has_block && !item_container {
            let inline_items: Vec<InlineItem> = items
                .into_iter()
                .map(|i| match i {
                    FlowItem::Inline(item) => item,
                    FlowItem::Block(_) => unreachable!(),
                })
                .collect();
            if inline_items.is_empty() {
                return;
            }
            self.make_inline_root(container, inline_items);
            return;
        }
        let mut run: Vec<InlineItem> = Vec::new();
        let mut children = Vec::new();
        for item in items {
            match item {
                FlowItem::Inline(inline) => run.push(inline),
                FlowItem::Block(id) => {
                    self.flush_run(container, &mut run, &mut children);
                    children.push(id);
                }
            }
        }
        self.flush_run(container, &mut run, &mut children);
        // CSS order is stable for equal values and affects layout, not
        // the DOM or keyboard focus sequence. Anonymous items use zero.
        if item_container {
            let start = usize::from(self.tree.boxes[container].has_legend).min(children.len());
            let values = &self.tree.boxes;
            // Generated boxes have no DOM node either. Their computed
            // order still applies. Anonymous text boxes use the initial value.
            let key = |id: &BoxId| values[*id].style.clone_order();
            if children[start..].iter().any(|id| key(id) != 0) {
                children[start..].sort_by_key(key);
                self.tree.paint_ranks.insert(container, 0);
            }
        }
        // Out-of-flow boxes attached while the children were built stay
        // after the in-flow ones.
        let container_box = &mut self.tree.boxes[container];
        let oof = std::mem::take(&mut container_box.children);
        container_box.children = children;
        container_box.children.extend(oof);
    }

    /// Wraps a run of inline items in an anonymous inline root, unless it is
    /// only white space between blocks.
    fn flush_run(
        &mut self,
        container: BoxId,
        run: &mut Vec<InlineItem>,
        children: &mut Vec<BoxId>,
    ) {
        if run.is_empty() {
            return;
        }
        let items = std::mem::take(run);
        let only_space = items.iter().all(|item| match item {
            InlineItem::Text(node) => self.dom.node(*node).as_text().is_some_and(|t| {
                t.chars()
                    .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C'))
            }),
            _ => false,
        });
        if only_space {
            return;
        }
        let parent_style = self.tree.boxes[container].style.clone();
        let style = self.styles.anonymous_block_style(&parent_style);
        let anon = self.make_anonymous(container, style);
        self.make_inline_root(anon, items);
        children.push(anon);
    }

    fn make_inline_root(
        &mut self,
        container: BoxId,
        items: impl IntoIterator<Item = InlineItem> + AsRef<[InlineItem]>,
    ) {
        self.own_items(container, items.as_ref());
        let context = InlineContext::build(
            self.tree,
            self.dom,
            self.styles,
            container,
            items,
            self.shaped.as_deref_mut(),
        );
        // The atomic boxes the builder met, nested ones included, are the
        // root's Taffy children; out-of-flow boxes hung off it come after.
        let atomic = context.boxes.clone();
        for id in &atomic {
            self.tree.boxes[*id].parent = Some(container);
        }
        let container_box = &mut self.tree.boxes[container];
        container_box.kind = BoxKind::InlineRoot;
        container_box.inline = Some(context);
        if container_box.children.is_empty() && atomic.is_empty() {
            return;
        }
        let oof: Vec<BoxId> = std::mem::take(&mut container_box.children)
            .into_iter()
            .filter(|c| !atomic.contains(c))
            .collect();
        container_box.children = atomic;
        container_box.children.extend(oof);
    }

    fn own_items(&mut self, owner: BoxId, items: &[InlineItem]) {
        for item in items {
            match item {
                InlineItem::Text(node) => {
                    self.tree.inline_owner.insert(*node, owner);
                }
                InlineItem::Atomic(id) => self.tree.boxes[*id].parent = Some(owner),
                InlineItem::Element {
                    node,
                    children,
                    first,
                    last,
                    ..
                } => {
                    if *first {
                        self.tree.inline_owner.insert(*node, owner);
                    }
                    if !*first || !*last {
                        self.tree
                            .split_inlines
                            .entry(*node)
                            .or_default()
                            .push(owner);
                    }
                    self.own_items(owner, children);
                }
                InlineItem::Pseudo(_) => {}
            }
        }
    }

    /// CSS 2.2 normal flow: lift a block through all enclosing inline
    /// boxes. The runs on either side keep their ancestors' styles and
    /// only the outer fragments have inline-start or inline-end decorations.
    fn collect_inline(
        &mut self,
        container: BoxId,
        node: NodeId,
        style: Arc<ComputedValues>,
        out: &mut Vec<FlowItem>,
    ) {
        let mut items = Vec::new();
        self.collect_pseudo(container, node, Pseudo::Before, &mut items);
        for child in self.dom.iter_rendered_children(node) {
            self.collect(container, child, &mut items);
        }
        self.collect_pseudo(container, node, Pseudo::After, &mut items);
        let mut first = true;
        let mut children = Vec::new();
        for item in items {
            match item {
                FlowItem::Inline(item) => children.push(item),
                FlowItem::Block(id) if self.tree.boxes[id].style.get_box().float.is_floating() => {
                    children.push(InlineItem::Atomic(id));
                }
                FlowItem::Block(id) => {
                    out.push(FlowItem::Inline(InlineItem::Element {
                        node,
                        style: style.clone(),
                        children: std::mem::take(&mut children),
                        first,
                        last: false,
                    }));
                    out.push(FlowItem::Block(id));
                    first = false;
                }
            }
        }
        out.push(FlowItem::Inline(InlineItem::Element {
            node,
            style,
            children,
            first,
            last: true,
        }));
    }
}

fn attr_px(dom: &Dom, el: NodeId, name: &str) -> Option<f32> {
    let value = dom.attr(el, name)?.trim();
    let digits: String = value
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    digits.parse::<f32>().ok().filter(|v| *v >= 0.0)
}

fn attr_count(dom: &Dom, el: NodeId, name: &str, default: f32) -> f32 {
    attr_px(dom, el, name)
        .filter(|v| *v > 0.0)
        .unwrap_or(default)
}

/// `line-height` as a length, with `normal` taken as 1.2 times the font size.
pub(crate) fn line_height_px(style: &ComputedValues) -> f32 {
    use style::values::computed::font::LineHeight;
    let font_size = style.clone_font_size().used_size().px();
    match style.get_font().line_height {
        LineHeight::Normal => font_size * 1.2,
        LineHeight::Number(n) => font_size * n.0,
        LineHeight::Length(l) => l.0.px(),
    }
}

/// What a replaced element is sized by when CSS does not say.
fn intrinsic_size(dom: &Dom, el: NodeId, style: &ComputedValues) -> Intrinsic {
    let data = dom.element(el).expect("replaced elements are elements");
    let font_size = style.clone_font_size().used_size().px();
    let line = line_height_px(style);
    let char_width = font_size * 0.55;
    let with_attrs = |default_width: f32, default_height: f32| {
        let width = attr_px(dom, el, "width");
        let height = attr_px(dom, el, "height");
        Intrinsic {
            width,
            height,
            ratio: match (width, height) {
                (Some(w), Some(h)) if h > 0.0 => Some(w / h),
                _ => None,
            },
            default_width,
            default_height,
        }
    };
    let fixed = |inline: f32, block: f32| {
        let (width, height) = if style.writing_mode.is_vertical()
            && matches!(
                &*data.name.local,
                "input" | "textarea" | "select" | "meter" | "progress"
            ) {
            (block, inline)
        } else {
            (inline, block)
        };
        Intrinsic {
            width: Some(width),
            height: Some(height),
            ratio: None,
            default_width: width,
            default_height: height,
        }
    };
    if *data.name.ns == *ns!(svg) {
        let mut size = with_attrs(300.0, 150.0);
        if size.ratio.is_none()
            && let Some(view_box) = dom.attr(el, "viewBox")
        {
            let parts: Vec<f32> = view_box
                .split([' ', ','])
                .filter(|p| !p.is_empty())
                .filter_map(|p| p.parse().ok())
                .collect();
            if parts.len() == 4 && parts[3] > 0.0 {
                size.ratio = Some(parts[2] / parts[3]);
            }
        }
        return size;
    }
    match &*data.name.local {
        "img" => with_attrs(0.0, 0.0),
        "canvas" => {
            let size = |name: &str| {
                dom.attr(el, name)
                    .and_then(catpaw_dom::canvas_dimension)
                    .map(|n| n as f32)
            };
            let width = size("width").unwrap_or(300.0);
            let height = size("height").unwrap_or(150.0);
            Intrinsic {
                width: Some(width),
                height: Some(height),
                ratio: (height > 0.0).then(|| width / height),
                default_width: 300.0,
                default_height: 150.0,
            }
        }
        "audio" => {
            if dom.attr(el, "controls").is_some() {
                fixed(300.0, 54.0)
            } else {
                fixed(0.0, 0.0)
            }
        }
        "video" | "iframe" | "frame" | "embed" | "object" => with_attrs(300.0, 150.0),
        "textarea" => fixed(
            attr_count(dom, el, "cols", 20.0) * char_width,
            attr_count(dom, el, "rows", 2.0) * line,
        ),
        "select" => {
            let longest = dom
                .descendants(el)
                .filter(|n| dom.is_html_element(*n, "option"))
                .map(|n| dom.text_content(n).trim().chars().count())
                .max()
                .unwrap_or(0) as f32;
            let rows = if dom.attr(el, "multiple").is_some() {
                attr_count(dom, el, "size", 4.0)
            } else {
                attr_count(dom, el, "size", 1.0)
            };
            fixed(longest * char_width + 24.0, rows * line)
        }
        "meter" | "progress" => fixed(font_size * 10.0, font_size),
        "input" => {
            let kind = dom
                .attr(el, "type")
                .map(|t| t.trim().to_ascii_lowercase())
                .unwrap_or_default();
            match kind.as_str() {
                "checkbox" | "radio"
                    if style.clone_appearance() == style::values::computed::Appearance::None =>
                {
                    fixed(0., 0.)
                }
                "checkbox" | "radio" => fixed(13.0, 13.0),
                "range" => fixed(129.0, 21.0),
                "color" => fixed(44.0, 23.0),
                "file" => fixed(250.0, line),
                "image" => with_attrs(0.0, 0.0),
                "submit" | "reset" | "button" => {
                    let label = dom
                        .attr(el, "value")
                        .map(str::to_string)
                        .unwrap_or_else(|| match kind.as_str() {
                            "submit" => "Submit".to_string(),
                            "reset" => "Reset".to_string(),
                            _ => String::new(),
                        });
                    // The UA style sheet gives the button its padding.
                    fixed(label.chars().count() as f32 * char_width, line)
                }
                _ => fixed(attr_count(dom, el, "size", 20.0) * char_width, line),
            }
        }
        _ => with_attrs(300.0, 150.0),
    }
}
