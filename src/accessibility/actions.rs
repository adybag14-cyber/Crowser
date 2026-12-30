//! Accessibility edits are created from an immutable snapshot, then
//! checked against the current document on the browser's owning thread.
use super::tree::{Node, Tree, state};
use crate::{browser::Browser, page::Content};
use catpaw_dom::NodeId;
use catpaw_web::{
    agent,
    input::{self, InputError},
};

pub(crate) type Handler = Box<dyn Fn(Action) -> bool + Send + Sync>;
pub(crate) struct Action {
    pub(super) dirty: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    epoch: u64,
    element: NodeId,
    edit: Edit,
}
enum Edit {
    Replace {
        old: String,
        new: String,
    },
    Options {
        desired: Vec<NodeId>,
        changed: Option<NodeId>,
    },
}

const MAX_EDIT: usize = 1024 * 1024;

impl Action {
    pub(crate) fn apply(self, browser: &mut Browser) -> bool {
        // Signal refresh only once this command reaches the owning thread.
        // A previously queued WebDriver command cannot consume this signal.
        if let Some(flag) = self.dirty {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
        let Some(page) = browser
            .tabs
            .values_mut()
            .find_map(|tab| match &mut tab.content {
                Content::Live(page) if page.state().epoch == self.epoch => Some(page),
                _ => None,
            })
        else {
            return false;
        };
        let id = self.element;
        let state = page.state();
        if !state.dom.borrow().contains(id)
            || !state.dom.borrow().is_connected(id)
            || agent::is_disabled(state, id)
        {
            return false;
        }
        match self.edit {
            Edit::Replace { old, new } => {
                let current = {
                    let d = state.dom.borrow();
                    if d.attr(id, "type")
                        .is_some_and(|s| s.eq_ignore_ascii_case("password"))
                        || d.attr(id, "aria-readonly") == Some("true")
                        || d.attr(id, "readonly").is_some()
                    {
                        return false;
                    }
                    agent::control_value(state, id).unwrap_or_else(|| d.text_content(id))
                };
                if current != old {
                    return false;
                }
                page.input_in(catpaw_engine::FrameId(0), |cx| input::fill(cx, id, &new))
                    .is_ok()
            }
            Edit::Options { desired, changed } => {
                if state.dom.borrow().is_html_element(id, "select") {
                    if desired.iter().any(|&item| {
                        !state.dom.borrow().contains(item) || agent::is_disabled(state, item)
                    }) {
                        return false;
                    }
                    return page
                        .input_in(catpaw_engine::FrameId(0), |cx| {
                            if desired.is_empty() {
                                input::clear_options(cx, id)
                            } else {
                                input::select_options(cx, id, &desired)
                            }
                        })
                        .is_ok();
                }
                // An ARIA widget controls its own value. Use its normal
                // activation behavior and check that the state really changed.
                let Some(child) = changed else { return false };
                if !state.dom.borrow().contains(child)
                    || !state.dom.borrow().ancestors(child).any(|p| p == id)
                    || agent::is_disabled(state, child)
                {
                    return false;
                }
                let want = desired.contains(&child);
                page.input_in(catpaw_engine::FrameId(0), |cx| {
                    input::click_element(cx, child)?;
                    let d = cx.dom();
                    if !d.contains(child) {
                        return Err(InputError::Detached);
                    }
                    Ok((d.attr(child, "aria-selected") == Some("true")) == want)
                })
                .unwrap_or(false)
            }
        }
    }
}

impl Tree {
    pub(super) fn epoch_at(&self, mut id: usize) -> Option<u64> {
        while let Some(parent) = self.nodes.get(id)?.parent {
            if parent == 0 {
                return self
                    .documents
                    .get(usize::try_from(self.nodes[id].position).ok()?)
                    .copied()
                    .filter(|v| *v != 0);
            }
            id = parent;
        }
        None
    }
    pub(super) fn selected(&self, id: usize) -> Vec<usize> {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&i| self.nodes[i].state & state::SELECTED != 0)
            .collect()
    }
    pub(super) fn select(&self, id: usize, method: &str, at: i32, dispatch: &Handler) -> bool {
        let node = &self.nodes[id];
        let (Some(epoch), Some(element)) = (self.epoch_at(id), node.source) else {
            return false;
        };
        let multiple = node.state & state::MULTISELECTABLE != 0;
        let before = self.selected(id);
        let mut target = before.clone();
        let mut changed = None;
        match method {
            "ClearSelection" => target.clear(),
            "SelectAll" if multiple => {
                target = node
                    .children
                    .iter()
                    .copied()
                    .filter(|&i| selectable(&self.nodes[i]))
                    .collect();
            }
            "SelectChild" | "DeselectChild" | "DeselectSelectedChild" => {
                let Ok(i) = usize::try_from(at) else {
                    return false;
                };
                let list = if method == "DeselectSelectedChild" {
                    &before
                } else {
                    &node.children
                };
                let Some(&child) = list.get(i) else {
                    return false;
                };
                if !selectable(&self.nodes[child]) {
                    return false;
                }
                changed = self.nodes[child].source;
                if method == "SelectChild" {
                    if !multiple {
                        target.clear();
                    }
                    if !target.contains(&child) {
                        target.push(child);
                    }
                } else {
                    target.retain(|&v| v != child);
                }
            }
            _ => return false,
        }
        if target == before {
            return true;
        }
        let Some(desired) = target
            .into_iter()
            .map(|i| self.nodes[i].source)
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        dispatch(Action {
            dirty: None,
            epoch,
            element,
            edit: Edit::Options { desired, changed },
        })
    }
    pub(super) fn replace_text(
        &self,
        id: usize,
        range: std::ops::Range<usize>,
        s: &str,
        dispatch: &Handler,
    ) -> bool {
        let n = &self.nodes[id];
        let (Some(epoch), Some(element), Some(old)) = (self.epoch_at(id), n.source, &n.text) else {
            return false;
        };
        if !n.editable()
            || old.get(range.clone()).is_none()
            || old.len() - range.len() + s.len() > MAX_EDIT
        {
            return false;
        }
        let mut new = old.clone();
        new.replace_range(range, s);
        dispatch(Action {
            dirty: None,
            epoch,
            element,
            edit: Edit::Replace {
                old: old.clone(),
                new,
            },
        })
    }
}

fn selectable(n: &Node) -> bool {
    n.state & state::ENABLED != 0 && n.state & state::SELECTABLE != 0
}

/// AT-SPI text offsets count characters. String payload lengths count
/// UTF-8 bytes. Never split a multibyte code point or overflow an index.
pub(super) fn text_span(text: &str, start: i32, end: i32) -> Option<std::ops::Range<usize>> {
    let position = |offset: i32| {
        text.char_indices()
            .map(|p| p.0)
            .chain(std::iter::once(text.len()))
            .nth(usize::try_from(offset).ok()?)
    };
    let first = position(start)?;
    let last = if end == -1 {
        text.len()
    } else {
        position(end)?
    };
    (first <= last).then_some(first..last)
}
pub(super) fn input_prefix(text: &str, length: i32) -> Option<&str> {
    let n = if length == -1 {
        text.len()
    } else {
        usize::try_from(length).ok()?.min(text.len())
    };
    text.get(..n)
}

pub(super) fn text_change<'a>(before: &'a str, after: &'a str) -> (usize, &'a str, &'a str) {
    let mut offset = 0;
    let mut start = 0;
    for (a, b) in before.chars().zip(after.chars()) {
        if a != b {
            break;
        }
        offset += 1;
        start += a.len_utf8();
    }
    let mut end = 0;
    for (a, b) in before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
    {
        if a != b {
            break;
        }
        end += a.len_utf8();
    }
    (
        offset,
        &before[start..before.len() - end],
        &after[start..after.len() - end],
    )
}
