//! Linux accessibility for WebDriver windows. Registration is limited to
//! the session's own accessibility bus. CLI renders have no bus dependency.
mod attributes;
mod bridge;
mod mapping;
mod roles;
mod table;
mod tree;
use crate::{browser::Browser, page::Content};
use bridge::Bridge;
use catpaw_dom::NodeId;
use tree::Tree;

#[derive(PartialEq, Eq)]
struct Key {
    tab: String,
    url: String,
    version: u64,
    epoch: u64,
    focused: Option<NodeId>,
}
pub(crate) struct Desktop {
    bridge: Bridge,
    last: Vec<Key>,
}
impl Desktop {
    pub(crate) fn start() -> Option<Self> {
        Some(Self {
            bridge: Bridge::start()?,
            last: Vec::new(),
        })
    }

    pub(crate) fn refresh(&mut self, browser: &Browser) {
        let mut keys = Vec::with_capacity(browser.tabs.len());
        for (tab, page) in &browser.tabs {
            let (focused, url) = match &page.content {
                Content::Live(p) => (
                    p.state().document_state.borrow().focused,
                    p.url().to_string(),
                ),
                Content::Static(_) => (None, page.url.to_string()),
            };
            keys.push(Key {
                tab: tab.clone(),
                url,
                version: page.with_dom(|d| d.version()),
                epoch: match &page.content {
                    Content::Live(p) => p.state().epoch,
                    Content::Static(_) => 0,
                },
                focused,
            });
        }
        if self.last == keys {
            return;
        }
        let mut tree = Tree::new();
        for (page, key) in browser.tabs.values().zip(&keys) {
            tree.documents.push(key.epoch);
            let title = page.title();
            let start = tree.nodes.len();
            page.with_dom(|d| mapping::document(&mut tree, d, key.url.clone(), title, key.focused));
            if let Content::Live(p) = &page.content {
                for node in &mut tree.nodes[start..] {
                    if node.text.is_some()
                        && let Some(id) = node.source
                        && let Some(value) = catpaw_web::agent::control_value(p.state(), id)
                    {
                        node.text = Some(value);
                    }
                }
            }
        }
        self.bridge.update(tree);
        self.last = keys;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree::{relation, role, state};
    fn sample(html: &str) -> Tree {
        let mut tree = Tree::new();
        let url = url::Url::parse("http://localhost/form").unwrap();
        let d = crate::page::parse(html, &url, true);
        mapping::document(&mut tree, &d, url.to_string(), "Form".into(), None);
        tree
    }
    fn id(t: &Tree, id: &str) -> usize {
        t.nodes
            .iter()
            .position(|n| n.attrs.get("id").is_some_and(|key| key == id))
            .unwrap()
    }
    #[test]
    fn form_names_states_and_two_way_descriptions() {
        let tree = sample(
            r#"<label for="size" id="title">Size</label>
        <input type=number id=size min=1 required readonly aria-describedby="hint hint">
        <span id="hint">In pixels</span><input type=password id=secret value="secret-password">"#,
        );
        let x = id(&tree, "size");
        let node = &tree.nodes[x];
        assert_eq!(node.role, role::SPIN_BUTTON);
        assert_eq!(node.name, "Size");
        assert_eq!(node.description, "In pixels");
        assert_ne!(node.state & state::READ_ONLY, 0);
        assert_ne!(node.state & state::REQUIRED, 0);
        assert!(
            node.relations
                .contains(&(relation::LABELLED_BY, vec![id(&tree, "title")]))
        );
        assert!(
            node.relations
                .contains(&(relation::DESCRIBED_BY, vec![id(&tree, "hint")]))
        );
        assert!(
            tree.nodes[id(&tree, "hint")]
                .relations
                .contains(&(relation::DESCRIPTION_FOR, vec![x]))
        );
        assert!(!format!("{tree:?}").contains("secret-password"));
    }
    #[test]
    fn hidden_subtrees_and_label_references() {
        let t = sample(
            r#"<span id=l hidden>Send message</span><section aria-hidden=true><button id=hidden>Hide</button></section>
        <button aria-labelledby=l aria-label=other aria-pressed=mixed id=send></button><div role=presentation><input type=checkbox id=box checked disabled></div>"#,
        );
        let send = &t.nodes[id(&t, "send")];
        assert_eq!(send.name, "Send message");
        assert_eq!(send.role, role::TOGGLE_BUTTON);
        assert_ne!(send.state & state::INDETERMINATE, 0);
        let boxed = &t.nodes[id(&t, "box")];
        assert_ne!(boxed.state & state::CHECKED, 0);
        assert_eq!(boxed.state & state::ENABLED, 0);
        assert!(
            !t.nodes
                .iter()
                .any(|n| n.attrs.get("id").is_some_and(|v| v == "hidden" || v == "l"))
        );
        for (i, n) in t.nodes.iter().enumerate() {
            for (j, &child) in n.children.iter().enumerate() {
                assert_eq!(t.nodes[child].parent, Some(i));
                assert_eq!(t.nodes[child].position, j as i32);
            }
        }
    }
    #[test]
    fn table_coordinates_use_rendered_positions_and_keep_author_indices() {
        let t = sample(
            r#"<table id=t aria-colcount=20><tr><th id=a rowspan=2>A</th><td id=b>B</td></tr>
            <tr><td id=c aria-colindex=8>C</td></tr></table>"#,
        );
        let table = t.nodes[id(&t, "t")].table.as_deref().unwrap();
        assert_eq!((table.rows, table.columns), (2, 2));
        assert_eq!(table.cell_at(&t, 1, 0).unwrap().0, id(&t, "a"));
        assert_eq!(table.cell_at(&t, 1, 1).unwrap().0, id(&t, "c"));
        assert_eq!(t.nodes[id(&t, "c")].attrs["colindex"], "8");
        assert!(table.cell_at(&t, 2, 0).is_none());
    }

    #[test]
    fn expose_resolved_link_and_range_values_for_native_controls() {
        let t = sample(
            r#"<a id=next href="next">Next</a><input type=range min=1 max=9 step=2 value=7 id=volume>"#,
        );
        assert_eq!(
            t.nodes[id(&t, "next")].link.as_deref(),
            Some("http://localhost/next")
        );
        let slider = &t.nodes[id(&t, "volume")];
        assert!(slider.supports_range());
        assert_eq!(slider.attrs["valuemax"], "9");
        assert_eq!(slider.attrs["valuenow"], "7");
        assert_eq!(slider.attrs["step"], "2");
    }
}
