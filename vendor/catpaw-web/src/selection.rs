//! The Selection API, over one live range.
//!
//! Each browsing-context document owns one selection and a direction.
//! The document receives a coalesced selectionchange task after changes.

use std::cmp::Ordering;

use catpaw_dom::{NodeId, NodeKind};
use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId};

use crate::generated as web;
use crate::page::Cx;
use crate::range::{self, Boundary};
use crate::{Web, node, platform_object};

/// Text controls own their selection separately from the document Range.
/// Queue UA events, with one selectionchange task per control.
pub fn text_selection_changed(cx: &Cx<'_>, node: NodeId, selected: bool) {
    if selected {
        crate::event_loop::queue_task(cx.page, "text control select", move |cx| {
            if cx.dom().contains(node) {
                crate::events::fire(cx, EventTargetRef::Node(node), "select", true, false);
            }
        });
    }
    if cx
        .page
        .singletons
        .borrow_mut()
        .pending_text_selections
        .insert(node)
    {
        crate::event_loop::queue_task(cx.page, "text control selectionchange", move |cx| {
            cx.page
                .singletons
                .borrow_mut()
                .pending_text_selections
                .remove(&node);
            let target = {
                let dom = cx.dom();
                if !dom.contains(node) {
                    return;
                }
                if dom.shadow_host(dom.root_of(node)).is_some() {
                    dom.owner_document(node)
                } else {
                    node
                }
            };
            crate::events::fire(
                cx,
                EventTargetRef::Node(target),
                "selectionchange",
                target == node,
                false,
            );
        });
    }
}

pub struct SelectionObject {
    document: NodeId,
    change_pending: bool,
    editor_initialized: bool,
    cleared_in: Option<NodeId>,
    /// The one range, pinned while selected.
    pub(crate) range: Option<ObjectId>,
    backwards: bool,
}
platform_object!(SelectionObject, Selection);

/// The document's one selection object.
pub(crate) fn selection(cx: &mut Cx<'_>) -> ObjectId {
    crate::window::singleton(
        cx,
        |s| &mut s.selection,
        |page| {
            page.alloc(SelectionObject {
                document: page.document(),
                change_pending: false,
                editor_initialized: false,
                cleared_in: None,
                range: None,
                backwards: false,
            })
        },
    )
}

pub(crate) fn for_document(cx: &mut Cx<'_>, document: NodeId) -> Option<ObjectId> {
    if document == cx.page.document() {
        return Some(selection(cx));
    }
    cx.page.frames.document_owner(document)?;
    let mut store = cx.page.singletons.borrow_mut();
    if let Some(&id) = store.child_selections.get(&document) {
        return Some(id);
    }
    let mut obsolete = vec![];
    store.child_selections.retain(|&doc, id| {
        if cx.page.frames.document_owner(doc).is_some() {
            return true;
        }
        obsolete.push(*id);
        false
    });
    drop(store);
    for id in obsolete {
        if let Ok(Some(range)) = current(cx, id) {
            cx.unpin(range);
        }
        cx.unpin(id);
    }
    let id = cx.page.alloc(SelectionObject {
        document,
        change_pending: false,
        editor_initialized: false,
        cleared_in: None,
        range: None,
        backwards: false,
    });
    cx.pin(id);
    cx.page
        .singletons
        .borrow_mut()
        .child_selections
        .insert(document, id);
    Some(id)
}

fn with<R>(cx: &Cx<'_>, this: ObjectId, f: impl FnOnce(&mut SelectionObject) -> R) -> Fallible<R> {
    cx.page.with::<SelectionObject, _>(this, f)
}

/// The selected range, if it is still there.
fn current(cx: &Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
    Ok(with(cx, this, |s| s.range)?.filter(|&id| cx.page.object_exists(id)))
}

/// Replaces the selection's range, releasing the old one.
fn set_range(
    cx: &mut Cx<'_>,
    this: ObjectId,
    range: Option<ObjectId>,
    backwards: bool,
) -> Fallible<()> {
    let same_bounds = match (current(cx, this)?, range) {
        (Some(a), Some(b)) => a == b || range::bounds_of(cx, a)? == range::bounds_of(cx, b)?,
        (None, None) => true,
        _ => false,
    };
    let (old, notify) = with(cx, this, |s| {
        let old = s.range;
        let notify = !s.change_pending && (!same_bounds || backwards != s.backwards);
        // Explicitly emptying the selection while focused must not make
        // a subsequent read recreate the caret in the same host.
        s.cleared_in = if range.is_none() {
            cx.page.document_state.borrow().focused
        } else {
            None
        };
        s.range = range;
        s.backwards = backwards;
        s.change_pending |= notify;
        (old, notify)
    })?;
    if notify {
        crate::event_loop::queue_task(cx.page, "selectionchange", move |cx| {
            if let Ok(doc) = with(cx, this, |s| {
                s.change_pending = false;
                s.document
            }) {
                crate::events::fire(
                    cx,
                    EventTargetRef::Node(doc),
                    "selectionchange",
                    false,
                    false,
                );
            }
        });
    }
    if let Some(id) = range {
        cx.pin(id);
    }
    if let Some(id) = old {
        cx.unpin(id);
    }

    // Document editing commands are materialized lazily by the bindings.
    // Keyboard edits also need the input controller when a selection first
    // enters a contenteditable host without a preceding execCommand.
    if let Some(id) = range
        && !with(cx, this, |s| s.editor_initialized)?
        && let (start, _) = range::bounds_of(cx, id)?
        && {
            let dom = cx.dom();
            std::iter::once(start.node)
                .chain(dom.ancestors(start.node))
                .find_map(|node| dom.attr(node, "contenteditable"))
                .is_some_and(|v| !v.eq_ignore_ascii_case("false"))
        }
    {
        with(cx, this, |s| s.editor_initialized = true)?;
        let _ = cx.script.eval_script(
            "Document.prototype.queryCommandSupported.call(document, 'delete')",
            "crowser:editing",
            1,
        );
    }
    Ok(())
}

fn in_this_document(cx: &Cx<'_>, this: ObjectId, node: NodeId) -> bool {
    let dom = cx.dom();
    let Ok(doc) = with(cx, this, |s| s.document) else {
        return false;
    };
    dom.owner_document(node) == doc && (dom.root_of(node) == doc || dom.is_connected(node))
}

fn check_offset(cx: &Cx<'_>, node: NodeId, offset: u32) -> Fallible<()> {
    node::check(cx, node)?;
    if matches!(cx.dom().kind(node), NodeKind::Doctype(_)) {
        return Err(Exception::invalid_node_type(
            "A doctype cannot be a selection boundary.",
        ));
    }
    if offset > range::node_length(&cx.dom(), node) {
        return Err(Exception::index_size(
            "The offset is larger than the node's length.",
        ));
    }
    Ok(())
}

/// Find the first rendered caret stop. Empty inline boxes and collapsed
/// leading white space do not create positions. Never descend into an
/// atomic control or a non-editable island.
fn first_caret(cx: &Cx<'_>, host: NodeId) -> Boundary {
    let dom = cx.dom();
    let start = |node| Boundary { node, offset: 0 };
    let style = |node, key| crate::stylesheets::computed_value(cx.page, node, None, key);
    for node in dom.descendants(host) {
        let Some(parent) = dom.parent(node) else {
            continue;
        };
        if dom
            .ancestors(node)
            .take_while(|&a| a != host)
            .any(|a| style(a, "display") == "none")
        {
            continue;
        }
        if let Some(text) = dom.node(node).as_text() {
            if matches!(style(parent, "visibility").as_str(), "hidden" | "collapse") {
                continue;
            }
            let whitespace = style(parent, "white-space");
            let skip = match whitespace.as_str() {
                "pre" | "pre-wrap" | "break-spaces" => 0,
                "pre-line" => text
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count(),
                _ => text
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 12))
                    .count(),
            };
            if skip < text.len() {
                return Boundary {
                    node,
                    offset: skip as u32,
                };
            }
        } else if dom.is_element(node) && style(node, "display") != "none" {
            let atomic = dom
                .attr(node, "contenteditable")
                .is_some_and(|s| s.eq_ignore_ascii_case("false"))
                || matches!(
                    dom.local_name(node).map(|name| name.as_ref() as &str),
                    Some(
                        "br" | "hr"
                            | "img"
                            | "input"
                            | "textarea"
                            | "select"
                            | "iframe"
                            | "video"
                            | "canvas"
                            | "object"
                            | "embed"
                    )
                );
            if atomic {
                return start(parent);
            }
        }
    }
    start(host)
}

/// Materialize the initial caret on demand, leaving an existing selection
/// alone across blur/focus and keeping child-document selections separate.
fn observed(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<ObjectId>> {
    if let Some(range) = current(cx, this)? {
        return Ok(Some(range));
    }
    let focused = cx.page.document_state.borrow().focused;
    if let Some(host) = focused
        && with(cx, this, |s| {
            s.document == cx.page.document() && s.cleared_in != focused
        })?
        && cx.dom().attr(host, "contenteditable").is_some_and(|v| {
            v.is_empty()
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("plaintext-only")
        })
    {
        let point = first_caret(cx, host);
        let range = range::new_range(cx, point, point);
        set_range(cx, this, Some(range), false)?;
        return Ok(Some(range));
    }
    Ok(None)
}

fn anchor_and_focus(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<(Boundary, Boundary)>> {
    let Some(range) = observed(cx, this)? else {
        return Ok(None);
    };
    let (start, end) = range::bounds_of(cx, range)?;
    let backwards = with(cx, this, |s| s.backwards)?;
    Ok(Some(if backwards {
        (end, start)
    } else {
        (start, end)
    }))
}

/// An unmodified horizontal arrow collapses a non-empty selection to
/// its visual edge. Use the live range rather than the direction in
/// which the author selected it.
pub(crate) fn collapse_horizontal(cx: &mut Cx<'_>, host: NodeId, right: bool) -> Fallible<()> {
    let this = selection(cx);
    let Some(id) = current(cx, this)? else {
        return Ok(());
    };
    let (start, end) = range::bounds_of(cx, id)?;
    let inside = |node| node == host || cx.dom().ancestors(node).any(|n| n == host);
    if start != end && inside(start.node) && inside(end.node) {
        let rtl = crate::stylesheets::computed_value(cx.page, host, None, "direction") == "rtl";
        let point = if right != rtl { end } else { start };
        select(cx, this, point, point)?;
    }
    Ok(())
}

/// Selects from `anchor` to `focus`, whichever comes first in the tree.
fn select(cx: &mut Cx<'_>, this: ObjectId, anchor: Boundary, focus: Boundary) -> Fallible<()> {
    // Points in different trees (one inside a shadow tree) cannot bound
    // one range: the selection collapses at the focus.
    let anchor = if cx.dom().root_of(anchor.node) == cx.dom().root_of(focus.node) {
        anchor
    } else {
        focus
    };
    let backwards = range::compare_points(&cx.dom(), focus, anchor) == Ordering::Less;
    let (start, end) = if backwards {
        (focus, anchor)
    } else {
        (anchor, focus)
    };
    let range = range::new_range(cx, start, end);
    set_range(cx, this, Some(range), backwards)?;
    let editing_host = {
        let dom = cx.dom();
        let mut host = None;
        for el in std::iter::once(focus.node).chain(dom.ancestors(focus.node)) {
            if let Some(value) = dom.attr(el, "contenteditable") {
                if value.eq_ignore_ascii_case("false") {
                    break;
                }
                if value.is_empty()
                    || value.eq_ignore_ascii_case("true")
                    || value.eq_ignore_ascii_case("plaintext-only")
                {
                    host = Some(el);
                }
            }
        }
        host.filter(|&n| {
            crate::element::is_focusable(&dom, n) && dom.owner_document(n) == dom.document()
        })
    };
    if let Some(host) = editing_host {
        crate::element::move_focus(cx, Some(host));
    }
    Ok(())
}

/// Find a text boundary in document order, using UTF-16 offsets throughout.
/// Paragraph and line movement use explicit breaks and block boundaries.
fn movement(
    dom: &catpaw_dom::Dom,
    focus: Boundary,
    forward: bool,
    grain: &str,
) -> Option<Boundary> {
    if !matches!(
        grain,
        "character"
            | "word"
            | "line"
            | "paragraph"
            | "sentence"
            | "lineboundary"
            | "paragraphboundary"
            | "sentenceboundary"
            | "documentboundary"
    ) {
        return None;
    }
    let root = dom.root_of(focus.node);
    let mut at = 0usize;
    let mut units = Vec::new();
    let mut positions = Vec::new();
    let mut last = None;
    let mut previous_block = None;
    let mut hard_break = false;
    let is_block = |node| {
        matches!(
            dom.local_name(node).map(|name| name.as_ref() as &str),
            Some(
                "body"
                    | "p"
                    | "div"
                    | "li"
                    | "pre"
                    | "tr"
                    | "td"
                    | "th"
                    | "table"
                    | "thead"
                    | "tbody"
                    | "tfoot"
                    | "col"
                    | "colgroup"
                    | "caption"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "blockquote"
                    | "section"
                    | "article"
            )
        )
    };
    for node in dom.descendants(root) {
        if dom.is_html_element(node, "br") {
            hard_break = true;
            continue;
        }
        let Some(text) = dom.node(node).as_text() else {
            continue;
        };
        if text.is_empty()
            || dom.ancestors(node).any(|el| {
                matches!(
                    dom.local_name(el).map(|name| name.as_ref() as &str),
                    Some("script" | "style" | "head" | "template")
                )
            })
        {
            continue;
        }
        let block = dom.ancestors(node).find(|&n| is_block(n));
        // Collapsed indentation between blocks contributes no caret stop.
        if text.chars().all(|c| c.is_ascii_whitespace())
            && !block.is_some_and(|b| dom.is_html_element(b, "pre"))
            && (dom.prev_sibling(node).is_none_or(is_block)
                || dom.next_sibling(node).is_none_or(is_block))
        {
            continue;
        }
        if (hard_break || previous_block != block)
            && !units.is_empty()
            && units.last() != Some(&'\n')
        {
            units.push('\n');
            positions.push(last?);
        }
        previous_block = block;
        hard_break = false;
        let mut offset = 0;
        if focus.node == node {
            at = units.len();
        }
        let before = node != focus.node
            && range::compare_points(dom, Boundary { node, offset }, focus) == Ordering::Less;
        for ch in text.chars() {
            positions.push(Boundary { node, offset });
            units.push(ch);
            offset += ch.len_utf16() as u32;
            if before || (node == focus.node && offset <= focus.offset) {
                at = units.len();
            }
        }
        last = Some(Boundary { node, offset });
    }
    positions.push(last?);
    let end = units.len();
    let boundary = |ch: char| {
        if grain.starts_with("sentence") {
            matches!(ch, '.' | '!' | '?' | '\n')
        } else {
            ch == '\n'
        }
    };
    if grain == "documentboundary" {
        at = if forward { end } else { 0 };
    } else if grain == "character" {
        at = if forward {
            (at + 1).min(end)
        } else {
            at.saturating_sub(1)
        };
    } else if grain == "word" {
        if forward {
            while at < end && units[at].is_whitespace() {
                at += 1;
            }
            while at < end && !units[at].is_whitespace() {
                at += 1;
            }
        } else {
            while at > 0 && units[at - 1].is_whitespace() {
                at -= 1;
            }
            while at > 0 && !units[at - 1].is_whitespace() {
                at -= 1;
            }
        }
    } else if forward {
        while at < end && !boundary(units[at]) {
            at += 1;
        }
        if at < end && (!grain.ends_with("boundary") || grain == "sentenceboundary") {
            at += 1;
        }
    } else {
        if at > 0 && !grain.ends_with("boundary") {
            at -= 1;
        }
        while at > 0 && !boundary(units[at - 1]) {
            at -= 1;
        }
    }
    positions.get(at).copied()
}

impl web::SelectionImpl for Web {
    fn anchor_node(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<NodeId>> {
        Ok(anchor_and_focus(cx, this)?.map(|(a, _)| a.node))
    }

    fn anchor_offset(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        Ok(anchor_and_focus(cx, this)?.map_or(0, |(a, _)| a.offset))
    }

    fn focus_node(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<Option<NodeId>> {
        Ok(anchor_and_focus(cx, this)?.map(|(_, f)| f.node))
    }

    fn focus_offset(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        Ok(anchor_and_focus(cx, this)?.map_or(0, |(_, f)| f.offset))
    }

    fn is_collapsed(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<bool> {
        Ok(anchor_and_focus(cx, this)?.is_none_or(|(a, f)| a == f))
    }

    fn range_count(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        Ok(u32::from(observed(cx, this)?.is_some()))
    }

    fn type_(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        Ok(match anchor_and_focus(cx, this)? {
            None => "None",
            Some((a, f)) if a == f => "Caret",
            Some(_) => "Range",
        }
        .to_string())
    }

    fn direction(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        let has_range = observed(cx, this)?.is_some();
        let backwards = with(cx, this, |s| s.backwards)?;
        Ok(match (has_range, backwards) {
            (false, _) => "none",
            (true, true) => "backward",
            (true, false) => "forward",
        }
        .to_string())
    }

    fn get_range_at(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<ObjectId> {
        match observed(cx, this)? {
            Some(range) if index == 0 => Ok(range),
            _ => Err(Exception::index_size(
                "The index is not 0, or there is no range.",
            )),
        }
    }

    /// Adds a range if there is none: a selection holds one.
    fn add_range(cx: &mut Cx<'_>, this: ObjectId, range: ObjectId) -> Fallible<()> {
        if observed(cx, this)?.is_some() {
            return Ok(());
        }
        let (start, _) = range::bounds_of(cx, range)?;
        if !in_this_document(cx, this, start.node) {
            return Ok(());
        }
        set_range(cx, this, Some(range), false)
    }

    fn remove_range(cx: &mut Cx<'_>, this: ObjectId, range: ObjectId) -> Fallible<()> {
        if observed(cx, this)? != Some(range) {
            return Err(Exception::not_found(
                "The range is not part of the selection.",
            ));
        }
        set_range(cx, this, None, false)
    }

    fn remove_all_ranges(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        set_range(cx, this, None, false)
    }

    fn empty(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        set_range(cx, this, None, false)
    }

    fn collapse(
        cx: &mut Cx<'_>,
        this: ObjectId,
        node: Option<NodeId>,
        offset: u32,
    ) -> Fallible<()> {
        let Some(node) = node else {
            return set_range(cx, this, None, false);
        };
        check_offset(cx, node, offset)?;
        if !in_this_document(cx, this, node) {
            return Ok(());
        }
        let point = Boundary { node, offset };
        select(cx, this, point, point)
    }

    fn set_position(
        cx: &mut Cx<'_>,
        this: ObjectId,
        node: Option<NodeId>,
        offset: u32,
    ) -> Fallible<()> {
        Self::collapse(cx, this, node, offset)
    }

    fn collapse_to_start(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let Some(range) = observed(cx, this)? else {
            return Err(Exception::invalid_state(
                "There is no selection to collapse.",
            ));
        };
        let (start, _) = range::bounds_of(cx, range)?;
        select(cx, this, start, start)
    }

    fn collapse_to_end(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let Some(range) = observed(cx, this)? else {
            return Err(Exception::invalid_state(
                "There is no selection to collapse.",
            ));
        };
        let (_, end) = range::bounds_of(cx, range)?;
        select(cx, this, end, end)
    }

    fn extend(cx: &mut Cx<'_>, this: ObjectId, node: NodeId, offset: u32) -> Fallible<()> {
        node::check(cx, node)?;
        if !in_this_document(cx, this, node) {
            return Ok(());
        }
        let Some((anchor, _)) = anchor_and_focus(cx, this)? else {
            return Err(Exception::invalid_state("There is no selection to extend."));
        };
        check_offset(cx, node, offset)?;
        select(cx, this, anchor, Boundary { node, offset })
    }

    fn set_base_and_extent(
        cx: &mut Cx<'_>,
        this: ObjectId,
        anchor_node: NodeId,
        anchor_offset: u32,
        focus_node: NodeId,
        focus_offset: u32,
    ) -> Fallible<()> {
        check_offset(cx, anchor_node, anchor_offset)?;
        check_offset(cx, focus_node, focus_offset)?;
        if !in_this_document(cx, this, anchor_node) || !in_this_document(cx, this, focus_node) {
            return Ok(());
        }
        select(
            cx,
            this,
            Boundary {
                node: anchor_node,
                offset: anchor_offset,
            },
            Boundary {
                node: focus_node,
                offset: focus_offset,
            },
        )
    }

    fn select_all_children(cx: &mut Cx<'_>, this: ObjectId, node: NodeId) -> Fallible<()> {
        node::check(cx, node)?;
        if matches!(cx.dom().kind(node), NodeKind::Doctype(_)) {
            return Err(Exception::invalid_node_type(
                "A doctype cannot be selected.",
            ));
        }
        if !in_this_document(cx, this, node) {
            return Ok(());
        }
        let length = cx.dom().children(node).count() as u32;
        select(
            cx,
            this,
            Boundary { node, offset: 0 },
            Boundary {
                node,
                offset: length,
            },
        )
    }

    fn modify(
        cx: &mut Cx<'_>,
        this: ObjectId,
        alter: Option<String>,
        direction: Option<String>,
        granularity: Option<String>,
    ) -> Fallible<()> {
        let alter = alter.unwrap_or_default().to_ascii_lowercase();
        if !matches!(alter.as_str(), "extend" | "move") {
            return Ok(());
        }
        let direction = direction.unwrap_or_default().to_ascii_lowercase();
        let forwards = match direction.as_str() {
            "forward" | "right" => true,
            "backward" | "left" => false,
            _ => return Ok(()),
        };
        let Some((anchor, focus)) = anchor_and_focus(cx, this)? else {
            return Ok(());
        };
        let grain = granularity.unwrap_or_default().to_ascii_lowercase();
        let visual = if grain == "character" && matches!(direction.as_str(), "left" | "right") {
            crate::layout::with_layout(cx.page, |tree, dom| {
                tree.visual_caret_step(dom, focus.node, focus.offset, forwards)
            })
            .map(|offset| Boundary {
                node: focus.node,
                offset,
            })
        } else {
            None
        };
        let Some(dest) = visual.or_else(|| movement(&cx.dom(), focus, forwards, &grain)) else {
            return Ok(());
        };
        select(
            cx,
            this,
            if alter == "extend" { anchor } else { dest },
            dest,
        )
    }

    fn delete_from_document(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        match observed(cx, this)? {
            Some(range) => <Web as web::RangeImpl>::delete_contents(cx, range),
            None => Ok(()),
        }
    }

    /// <https://w3c.github.io/selection-api/#dom-selection-containsnode>
    fn contains_node(
        cx: &mut Cx<'_>,
        this: ObjectId,
        node: NodeId,
        allow_partial_containment: bool,
    ) -> Fallible<bool> {
        node::check(cx, node)?;
        let Some(range) = observed(cx, this)? else {
            return Ok(false);
        };
        let (start, end) = range::bounds_of(cx, range)?;
        let dom = cx.dom();
        if dom.root_of(node) != dom.root_of(start.node) {
            return Ok(false);
        }
        let first = Boundary { node, offset: 0 };
        let last = Boundary {
            node,
            offset: range::node_length(&dom, node),
        };
        let starts_before =
            |p: Boundary| range::compare_points(&dom, start, p) != Ordering::Greater;
        let ends_after = |p: Boundary| range::compare_points(&dom, p, end) != Ordering::Greater;
        Ok(if allow_partial_containment {
            starts_before(last) && ends_after(first)
        } else {
            starts_before(first) && ends_after(last)
        })
    }

    fn stringify(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        match observed(cx, this)? {
            Some(range) => {
                let (start, end) = range::bounds_of(cx, range)?;
                if start == end {
                    return Ok(String::new());
                }
                if cx.dom().owner_document(start.node) != cx.page.document() {
                    return <Web as web::RangeImpl>::stringify(cx, range);
                }
                Ok(crate::layout::with_layout(cx.page, |tree, dom| {
                    let mut result = String::new();
                    for (node, span) in range::fragments(dom, start, end) {
                        if let Some((a, b)) = span {
                            if let Some(text) = tree.selected_text(dom, node, a, b) {
                                result.push_str(&text);
                            }
                        } else if dom.is_html_element(node, "br") {
                            result.push('\n');
                        }
                    }
                    result
                }))
            }
            None => Ok(String::new()),
        }
    }
}
