//! Frontend DOM visibility is per session. A collapsed parent has an ID
//! and a child count. Its text children do not have public IDs until the
//! session expands it. Whitespace-only children can be hidden independently.
use super::{Connection, Result, V, json};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct View {
    known: HashSet<usize>,
    expanded: HashSet<usize>,
}

impl View {
    fn remember(&mut self, node: &V) {
        let Some(id) = node["nodeId"].as_u64().map(|n| n as usize) else {
            return;
        };
        self.known.insert(id);
        if let Some(children) = node["children"].as_array() {
            self.expanded.insert(id);
            for child in children {
                self.remember(child);
            }
        }
    }
}

fn visible(text: &str, whitespace: bool) -> bool {
    whitespace || !text.chars().all(|c| c.is_whitespace() && c != '\u{a0}')
}

impl Connection {
    pub(super) fn send_document(&mut self, depth: i64) -> Result<V> {
        let node = self.node_json(1, depth)?;
        let mut view = View::default();
        view.remember(&node);
        self.dom_views
            .insert((self.sid.clone(), self.b.current.clone()), view);
        Ok(json!({"root":node}))
    }

    pub(super) fn expand_dom(&mut self, id: usize, depth: i64) -> Result<()> {
        let mut node = self.node_json(id, depth)?;
        let view = self
            .dom_views
            .entry((self.sid.clone(), self.b.current.clone()))
            .or_default();
        view.remember(&node);
        let nodes = node["children"].take();
        self.event("DOM.setChildNodes", json!({"parentId":id,"nodes":nodes}));
        Ok(())
    }

    pub(super) fn character_change(&mut self, id: usize, old: &str) -> Result<()> {
        let Some((parent, previous, previous_filtered, count, text)) =
            self.b.tab()?.with_dom(|d| {
                let nodes = d.traverse(d.document()).collect::<Vec<_>>();
                let n = *nodes.get(id.checked_sub(1)?)?;
                let text = d.node(n).as_text()?.to_owned();
                let p = d.parent(n)?;
                let node_id = |n| nodes.iter().position(|&v| v == n).map_or(0, |i| i + 1);
                let mut previous = None;
                let mut previous_filtered = None;
                let mut count = 0;
                let mut before = true;
                for child in d.children(p) {
                    let shown = d.node(child).as_text().is_none_or(|t| visible(t, false));
                    if shown {
                        count += 1;
                    }
                    if child == n {
                        before = false;
                    }
                    if before {
                        previous = Some(child);
                        if shown {
                            previous_filtered = Some(child);
                        }
                    }
                }
                Some((
                    node_id(p),
                    previous.map_or(0, node_id),
                    previous_filtered.map_or(0, node_id),
                    count,
                    text,
                ))
            })
        else {
            return Ok(());
        };
        if old == text {
            return Ok(());
        }
        let current = &self.b.current;
        let sessions: Vec<_> = self
            .dom_views
            .iter()
            .filter_map(|((sid, tab), view)| {
                (current == tab
                    && view.known.contains(&parent)
                    && self.enabled.contains(&format!("{sid}:DOM.enable")))
                .then_some((sid.clone(), view.expanded.contains(&parent)))
            })
            .collect();
        let node = self.node_json(id, 0)?;
        for (sid, expanded) in sessions {
            let all = self.whitespace.contains(&sid);
            let was = visible(old, all);
            let shown = visible(&text, all);
            if !expanded {
                if was != shown {
                    self.send(
                        &sid,
                        "DOM.childNodeCountUpdated",
                        json!({"nodeId":parent,"childNodeCount":count}),
                    );
                }
                continue;
            }
            match(was,shown){
                (true,false)=>self.send(&sid,"DOM.childNodeRemoved",json!({"parentNodeId":parent,"nodeId":id})),
                (false,true)=>self.send(&sid,"DOM.childNodeInserted",json!({"parentNodeId":parent,"previousNodeId":if all{previous}else{previous_filtered},"node":node})),
                (true,true)=>self.send(&sid,"DOM.characterDataModified",json!({"nodeId":id,"characterData":text})),
                _=>{}
            }
        }
        Ok(())
    }
}
