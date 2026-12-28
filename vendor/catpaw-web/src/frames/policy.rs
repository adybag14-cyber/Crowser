//! Browsing context groups for top-level documents. Existing WindowProxy
//! handles must see the old context as closed after an opener policy switch.
use super::{FrameId, FrameTree};
use crate::page::PageState;
use std::collections::HashMap;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    #[default]
    UnsafeNone,
    SameOrigin,
    SameOriginPlusCoep,
    AllowPopups,
    NoOpenerAllowPopups,
}

#[derive(Clone, Debug)]
struct Policy {
    mode: Mode,
    origin: Option<String>,
}

#[derive(Default, Debug)]
pub(super) struct Groups {
    next: u64,
    groups: HashMap<FrameId, u64>,
    documents: HashMap<FrameId, Policy>,
}

// A single Structured Field token, optionally followed by parameters.
// Reject lists, duplicate fields, stray whitespace and malformed parameters.
fn token<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut fields = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name));
    let mut input = fields.next()?.1.trim_matches([' ', '\t']);
    if fields.next().is_some() {
        return None;
    }
    let end = input.find(';').unwrap_or(input.len());
    let policy = &input[..end];
    input = &input[end..];
    while !input.is_empty() {
        input = input.strip_prefix(';')?.trim_start_matches(' ');
        let first = input.as_bytes().first()?;
        if *first != b'*' && !first.is_ascii_lowercase() {
            return None;
        }
        input = input.trim_start_matches(|c: char| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || "_.*-".contains(c)
        });
        if let Some(value) = input.strip_prefix('=') {
            if let Some(rest) = value.strip_prefix('"') {
                let mut chars = rest.chars();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => {
                            if !matches!(chars.next()?, '\\' | '"') {
                                return None;
                            }
                        }
                        ' '..='~' => {}
                        _ => return None,
                    }
                }
                input = chars.as_str();
            } else {
                let end = value.find(';').unwrap_or(value.len());
                let bare = &value[..end];
                let valid = bare
                    .as_bytes()
                    .first()
                    .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'*')
                    && bare
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_\x60|~:/".contains(c));
                if !(valid || matches!(bare, "?0" | "?1") || bare.parse::<i64>().is_ok()) {
                    return None;
                }
                input = &value[end..];
            }
        }
    }
    Some(policy)
}

impl Mode {
    fn from_headers(headers: &[(String, String)]) -> Self {
        match token(headers, "cross-origin-opener-policy") {
            Some("same-origin")
                if matches!(
                    token(headers, "cross-origin-embedder-policy"),
                    Some("require-corp" | "credentialless")
                ) =>
            {
                Self::SameOriginPlusCoep
            }
            Some("same-origin") => Self::SameOrigin,
            Some("same-origin-allow-popups") => Self::AllowPopups,
            Some("noopener-allow-popups") => Self::NoOpenerAllowPopups,
            _ => Self::UnsafeNone,
        }
    }
}

impl Policy {
    fn matches(&self, next: &Self, opening: bool) -> bool {
        if self.mode == Mode::UnsafeNone && next.mode == Mode::UnsafeNone {
            return true;
        }
        if opening
            && matches!(self.mode, Mode::AllowPopups | Mode::NoOpenerAllowPopups)
            && next.mode == Mode::UnsafeNone
        {
            return true;
        }
        self.mode == next.mode
            && (!opening || next.mode != Mode::NoOpenerAllowPopups)
            && self.origin.is_some()
            && self.origin == next.origin
    }
}

impl FrameTree {
    pub fn same_group(&self, from: FrameId, to: FrameId) -> bool {
        self.group(from) == self.group(to)
    }
    pub(super) fn group(&self, frame: FrameId) -> u64 {
        self.policy
            .groups
            .get(&self.top_of(frame))
            .copied()
            .unwrap_or(0)
    }
    pub(super) fn force_noopener(&self, opener: FrameId, page: &PageState) -> bool {
        let top = self.top_of(opener);
        top != opener
            && self.policy.documents.get(&top).is_some_and(|policy| {
                matches!(policy.mode, Mode::SameOrigin | Mode::SameOriginPlusCoep)
                    && (policy.origin.is_none()
                        || policy.origin.as_deref() != page.storage_origin())
            })
    }
    pub(super) fn popup_group(&mut self, frame: FrameId, opener: FrameId) {
        let group = self.group(opener);
        self.policy.groups.insert(frame, group);
    }
    pub(super) fn switch_group(&mut self, frame: FrameId) {
        self.policy.next += 1;
        self.policy.groups.insert(frame, self.policy.next);
        self.names.remove(&frame);
        if self.is_popup(frame) {
            self.disowned.insert(frame);
        }
        for &other in &self.popups {
            if let Some(&parent) = self.parents.get(&other)
                && self.top_of(parent) == frame
            {
                self.disowned.insert(other);
            }
        }
    }
    pub(super) fn forget_group(&mut self, frame: FrameId) {
        self.policy.groups.remove(&frame);
        self.policy.documents.remove(&frame);
    }
    pub(super) fn commit_opener_policy(
        &mut self,
        frame: FrameId,
        page: &PageState,
        headers: &[(String, String)],
    ) -> bool {
        if self.top_of(frame) != frame {
            return false;
        }
        let url = page.url.borrow();
        if url.scheme() == "about" && url.path() == "blank" {
            return false;
        }
        let mode = if crate::window::is_secure(&url) {
            Mode::from_headers(headers)
        } else {
            Mode::UnsafeNone
        };
        let incoming = Policy {
            mode,
            origin: page.storage_origin().map(str::to_owned),
        };
        let previous = self.policy.documents.get(&frame);
        let opening = previous.is_none();
        let fallback = Policy {
            mode: Mode::UnsafeNone,
            origin: None,
        };
        let source = previous.or_else(|| {
            let opener = self.opener_of(frame)?;
            let top = self.top_of(opener);
            let policy = self.policy.documents.get(&top)?;
            if top != opener
                && self.active_document(opener).is_none_or(|doc| {
                    policy.origin.is_none() || doc.storage_origin() != policy.origin.as_deref()
                })
            {
                return Some(&fallback);
            }
            Some(policy)
        });
        if source.is_some_and(|p| !p.matches(&incoming, opening)) {
            self.switch_group(frame);
        }
        self.policy.documents.insert(frame, incoming);
        mode == Mode::SameOriginPlusCoep
    }
}
