//! A template with a matching processing instruction redirects parser
//! insertions until the template is popped, including during document.write.
use super::{Dom, NodeId, NodeKind, ns};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct Patch {
    pub parent: NodeId,
    start: NodeId,
    end: Option<NodeId>,
}

fn space(c: char) -> bool {
    matches!(c, '\n' | '\t' | '\r' | ' ')
}

// XML pseudo-attributes are case sensitive. A duplicate or malformed
// attribute invalidates the whole instruction, including earlier fields.
fn marker_name(mut text: &str) -> Option<String> {
    let mut names = HashSet::new();
    let mut name = None;
    text = text.trim_start_matches(space);
    while !text.is_empty() {
        let end = text.find(|c: char| c == '=' || space(c))?;
        let key = &text[..end];
        if !key.starts_with(|c: char| c.is_alphabetic() || matches!(c, '_' | ':'))
            || !key
                .chars()
                .all(|c| c.is_alphanumeric() || "_:-.".contains(c))
            || !names.insert(key)
        {
            return None;
        }
        text = text[end..]
            .trim_start_matches(space)
            .strip_prefix('=')?
            .trim_start_matches(space);
        let q @ ('\'' | '"') = text.chars().next()? else {
            return None;
        };
        let (value, tail) = text[1..].split_once(q)?;
        if value.contains('<') || (!tail.is_empty() && !tail.starts_with(space)) {
            return None;
        }
        let mut decoded = String::new();
        let mut rest = value;
        while let Some((part, after)) = rest.split_once('&') {
            decoded.push_str(part);
            let (entity, after) = after.split_once(';')?;
            let character = match entity {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                _ if entity.starts_with("#x") => {
                    char::from_u32(u32::from_str_radix(&entity[2..], 16).ok()?)?
                }
                _ => char::from_u32(entity.strip_prefix('#')?.parse().ok()?)?,
            };
            decoded.push(character);
            rest = after;
        }
        if key == "name" {
            decoded.push_str(rest);
            name = Some(decoded);
        }
        text = tail.trim_start_matches(space);
    }
    name
}

impl Patch {
    pub fn prepare(dom: &mut Dom, scope: NodeId, template: NodeId) -> Option<Self> {
        let name = dom.attr(template, "for").filter(|n| !n.is_empty())?;
        let start = dom.descendants(scope).find(|&n| matches!(
            dom.kind(n), NodeKind::ProcessingInstruction{target,data}
                if matches!(target.as_str(),"marker"|"start") && marker_name(data).as_deref()==Some(name)
        ))?;
        let parent = dom.parent(start)?;
        if dom.element(parent).is_some_and(|e| {
            e.name.ns == ns!(mathml)
                && matches!(
                    &*e.name.local,
                    "annotation-xml" | "mi" | "mo" | "mn" | "ms" | "mtext"
                )
        }) {
            return None;
        }
        let mut end = Some(start);
        if matches!(dom.kind(start),NodeKind::ProcessingInstruction{target,..} if target=="start") {
            let mut depth = 0usize;
            end = dom.next_sibling(start);
            while let Some(node) = end {
                if let NodeKind::ProcessingInstruction { target, .. } = dom.kind(node) {
                    match target.as_str() {
                        "start" => depth += 1,
                        "end" if depth == 0 => break,
                        "end" => depth -= 1,
                        _ => {}
                    }
                }
                end = dom.next_sibling(node);
                dom.detach(node);
            }
        }
        Some(Self { parent, start, end })
    }
    pub fn before(self, dom: &Dom) -> Option<NodeId> {
        self.end
            .filter(|&node| dom.contains(node) && dom.parent(node) == Some(self.parent))
    }
    pub fn finish(self, dom: &mut Dom) {
        for id in [Some(self.start), self.end].into_iter().flatten() {
            if dom.contains(id) && dom.parent(id) == Some(self.parent) {
                dom.detach(id);
            }
        }
    }
}
