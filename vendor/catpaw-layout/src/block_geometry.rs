//! Border boxes in a normal horizontal block formatting context. Inline
//! metrics cannot change a definite block height. For CSSOM geometry alone
//! we can defer inline formatting until something observes its result.
//! This is not a paint tree. Bail out on any ambiguous sizing or placement.

use crate::{Rect, query};
use catpaw_dom::{Dom, NodeId, NodeKind, NodeTable, QuirksMode};
use catpaw_style::StyleEngine;
use style::computed_values::position::T as Position;
use style::properties::ComputedValues;
use style::values::computed::{ScrollSnapStrictness, Size};
use style::values::specified::box_::{DisplayInside, DisplayOutside, Overflow};
use stylo_taffy::{Axes, TaffyStyloStyle};
use taffy::{CoreStyle, LengthPercentage, LengthPercentageAuto};

/// Measurable ordinary blocks in document coordinates. All have the body
/// as their offset parent. The root and body themselves are not exposed.
pub struct BlockGeometry {
    rects: NodeTable<Rect>,
    body: NodeId,
}

fn dimension(size: &Size) -> Option<Option<f32>> {
    match size {
        Size::Auto => Some(None),
        Size::LengthPercentage(value) => Some(Some(value.0.to_length()?.px())),
        _ => None,
    }
}

fn zero<T: Copy + PartialEq>(edges: taffy::Rect<T>, value: T) -> bool {
    [edges.left, edges.top, edges.right, edges.bottom] == [value; 4]
}

fn plain(style: &ComputedValues) -> bool {
    let b = style.get_box();
    let wrapper = TaffyStyloStyle(style, Axes::Horizontal, false, None, None);
    let min = wrapper.min_size();
    let max = wrapper.max_size();
    b.position == Position::Static
        && !b.float.is_floating()
        && !style.writing_mode.is_vertical()
        && style.writing_mode.is_bidi_ltr()
        && !style.get_column().is_multicol()
        && style.clone_contain().is_empty()
        && style.clone_container_type().is_empty()
        && style.clone_text_box_trim().is_empty()
        && !query::establishes_containing_block(style)
        && b.overflow_x == Overflow::Visible
        && b.overflow_y == Overflow::Visible
        && b.scroll_snap_type.strictness == ScrollSnapStrictness::None
        && min.width.is_auto()
        && min.height.is_auto()
        && max.width.is_auto()
        && max.height.is_auto()
        && wrapper.aspect_ratio().is_none()
        && zero(wrapper.margin(), LengthPercentageAuto::length(0.0))
        && zero(wrapper.padding(), LengthPercentage::length(0.0))
        && zero(wrapper.border(), LengthPercentage::length(0.0))
}

impl BlockGeometry {
    pub fn measure(dom: &Dom, styles: &StyleEngine, width: f32) -> Option<Self> {
        if dom.quirks_mode() != QuirksMode::NoQuirks
            || !dom.top_layer().is_empty()
            || styles.has_size_containers()
        {
            return None;
        }
        let root = dom.child_elements(dom.document()).next()?;
        if !dom.is_html_element(root, "html") {
            return None;
        }
        let body = dom
            .child_elements(root)
            .find(|&id| dom.is_html_element(id, "body"))?;
        let mut result = Self {
            rects: NodeTable::default(),
            body,
        };
        result.flow(dom, styles, root, Rect::new(0., 0., width, 0.), 0)?;
        Some(result)
    }
    pub fn get(&self, node: NodeId) -> Option<(Rect, NodeId)> {
        Some((*self.rects.get(node)?, self.body))
    }

    /// An auto-height block can only contain other measured blocks.
    /// A fixed-height block can contain inline content, provided nothing
    /// escapes its formatting context (e.g. a float).
    fn flow(
        &mut self,
        dom: &Dom,
        styles: &StyleEngine,
        node: NodeId,
        mut bounds: Rect,
        depth: usize,
    ) -> Option<f32> {
        if depth > 48 {
            return None;
        }
        let style = styles.plain_flow_style(node)?;
        let display = style.clone_display();
        if display.is_none() {
            return Some(0.);
        }
        let element = dom.element(node)?;
        if !element.is_html()
            || element.shadow_root.is_some()
            || !matches!(
                &*element.name.local,
                "html"
                    | "body"
                    | "main"
                    | "article"
                    | "section"
                    | "aside"
                    | "header"
                    | "footer"
                    | "nav"
                    | "div"
                    | "p"
                    | "address"
                    | "figure"
                    | "figcaption"
                    | "blockquote"
                    | "pre"
                    | "span"
                    | "a"
                    | "ul"
                    | "ol"
                    | "li"
                    | "dl"
                    | "dt"
                    | "dd"
                    | "form"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            )
            || (depth == 1 && node != self.body)
            || display.is_list_item()
            || display.outside() != DisplayOutside::Block
            || display.inside() != DisplayInside::Flow
            || !plain(&style)
        {
            return None;
        }
        let position = style.get_position();
        let height = dimension(&position.height)?;
        let width = dimension(&position.width)?;
        if depth == 0 && (height.is_some() || width.is_some()) {
            return None;
        }
        if let Some(w) = width {
            bounds.width = w;
        }
        let mut total = 0.;
        for child in dom.children(node) {
            match dom.kind(child) {
                NodeKind::Comment(_) => {}
                NodeKind::Text(text) if text.is_empty() || height.is_some() => {}
                NodeKind::Element(_) if height.is_some() => {
                    for id in dom.traverse(child) {
                        if !dom.is_element(id) {
                            continue;
                        }
                        let e = dom.element(id)?;
                        if !e.is_html()
                            || e.shadow_root.is_some()
                            || matches!(
                                &*e.name.local,
                                "slot"
                                    | "ruby"
                                    | "rt"
                                    | "rp"
                                    | "br"
                                    | "wbr"
                                    | "details"
                                    | "summary"
                            )
                            || crate::is_replaced(dom, id)
                        {
                            return None;
                        }
                        let s = styles.plain_flow_style(id)?;
                        let d = s.clone_display();
                        if d.is_list_item()
                            || d.outside() != DisplayOutside::Inline
                            || d.inside() != DisplayInside::Flow
                            || s.get_box().float.is_floating()
                            || s.get_box().position != Position::Static
                            || !s.clone_contain().is_empty()
                            || !s.clone_container_type().is_empty()
                            || query::establishes_containing_block(&s)
                            || s.get_column().is_multicol()
                        {
                            return None;
                        }
                    }
                }
                NodeKind::Element(_) => {
                    let at = Rect::new(bounds.x, bounds.y + total, bounds.width, 0.);
                    total += self.flow(dom, styles, child, at, depth + 1)?;
                }
                _ => return None,
            }
        }
        bounds.height = height.unwrap_or(total);
        if depth > 1 {
            self.rects.insert(node, bounds);
        }
        Some(bounds.height)
    }
}
