//! Optional inspector-side function counts for classic scripts and
//! named eval sources. The journal keeps text and scalar IDs only.
use super::{CodeBlock, Constant, SourcePath};
use crate::Context;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_SOURCES: usize = 1024;
const MAX_FUNCTIONS: usize = 65536;
const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Entry counts for a compiled function in UTF-16 source coordinates.
#[derive(Clone, Debug)]
pub struct FunctionInfo {
    /// Function name, empty for the outer script.
    pub name: String,
    /// First code unit.
    pub start: usize,
    /// End of the function, exclusive.
    pub end: usize,
    /// Recorded invocations.
    pub calls: u64,
}

/// A source and the function ranges compiled in it.
#[derive(Clone, Debug)]
pub struct ScriptInfo {
    /// The VM's identity for the outer code block.
    pub id: u64,
    /// Source name as supplied by the loader or a sourceURL directive.
    pub url: String,
    /// Whether the script explicitly specifies its own sourceURL.
    pub named: bool,
    /// The original script.
    pub source: Rc<str>,
    /// Outer script followed by compiled functions in source order.
    pub functions: Vec<FunctionInfo>,
}

#[derive(Debug, Default)]
pub(super) struct Journal {
    scripts: Vec<ScriptInfo>,
    lookup: HashMap<u64, (usize, usize)>,
    bytes: usize,
}
fn source_url(source: &str) -> Option<&str> {
    source.lines().rev().find_map(|line| {
        let line = line.trim();
        let comment = line
            .strip_prefix("//#")
            .or_else(|| line.strip_prefix("//@"))?
            .trim();
        let url = comment.strip_prefix("sourceURL=")?.trim();
        (!url.is_empty() && !url.chars().any(char::is_whitespace)).then_some(url)
    })
}
impl Journal {
    fn register(&mut self, block: &CodeBlock, source: &str, url: Option<&str>) {
        if self.lookup.contains_key(&block.debug_id)
            || self.scripts.len() >= MAX_SOURCES
            || self.lookup.len() >= MAX_FUNCTIONS
            || source.len() > MAX_BYTES - self.bytes
        {
            return;
        }
        let name = source_url(source);
        let Some(url) = name.or(url) else {
            return;
        };
        let length = source.encode_utf16().count();
        let mut ranges = Vec::new();
        let mut pending = vec![block];
        while let Some(item) = pending.pop() {
            if self.lookup.len() + ranges.len() >= MAX_FUNCTIONS {
                break;
            }
            if item.debug_id == block.debug_id {
                ranges.push((
                    item.debug_id,
                    FunctionInfo {
                        name: String::new(),
                        start: 0,
                        end: length,
                        calls: 0,
                    },
                ));
            } else if let Some((start, end)) = item.source_info().text_spanned().offsets()
                && start < end
                && end <= length
            {
                ranges.push((
                    item.debug_id,
                    FunctionInfo {
                        name: item.name().to_std_string_lossy(),
                        start,
                        end,
                        calls: 0,
                    },
                ));
            }
            for entry in &item.constants {
                if let Constant::Function(function) = entry {
                    pending.push(function);
                }
            }
        }
        ranges.sort_by_key(|(_, f)| (f.start, std::cmp::Reverse(f.end)));
        let functions = ranges
            .into_iter()
            .enumerate()
            .map(|(i, (key, entry))| {
                self.lookup.insert(key, (self.scripts.len(), i));
                entry
            })
            .collect();
        self.bytes += source.len();
        self.scripts.push(ScriptInfo {
            id: block.debug_id,
            url: url.to_owned(),
            named: name.is_some(),
            source: Rc::from(source),
            functions,
        });
    }

    pub(super) fn enter(&mut self, block: &CodeBlock) {
        if matches!(block.path(), SourcePath::Eval)
            && !self.lookup.contains_key(&block.debug_id)
            && block.source_info().text_spanned().offsets().is_none()
            && let Some(text) = block.source_info().text_spanned().all_units()
            && text.len() <= MAX_BYTES - self.bytes
        {
            self.register(block, &String::from_utf16_lossy(text), None);
        }
        if let Some(&(script, function)) = self.lookup.get(&block.debug_id) {
            let slot = &mut self.scripts[script].functions[function].calls;
            *slot = slot.saturating_add(1);
        }
    }
}
impl Context {
    /// Enable or discard the script journal. Repeated enable preserves
    /// entries for other debugger sessions attached to the same document.
    pub fn set_script_journal(&mut self, enabled: bool) {
        if enabled {
            self.vm.journal.get_or_insert_with(Default::default);
        } else {
            self.vm.journal = None;
        }
    }

    /// Register a compiled author script before its initial evaluation.
    pub fn record_script(&mut self, block: &CodeBlock, source: &str, url: &str) {
        if let Some(log) = self.vm.journal.as_mut() {
            log.register(block, source, Some(url));
        }
    }

    /// Snapshot the current journal.
    #[must_use]
    pub fn script_journal(&self) -> &[ScriptInfo] {
        self.vm
            .journal
            .as_ref()
            .map_or(&[], |j| j.scripts.as_slice())
    }
}
