//! Linux accessibility for WebDriver windows. Registration is limited to
//! the session's own accessibility bus. CLI renders have no bus dependency.
mod actions;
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
    changed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Desktop {
    pub(crate) fn start(dispatch: actions::Handler) -> Option<Self> {
        let changed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = changed.clone();
        Some(Self {
            bridge: Bridge::start(Box::new(move |mut request| {
                request.dirty = Some(flag.clone());
                dispatch(request)
            }))?,
            changed,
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
        if !self
            .changed
            .swap(false, std::sync::atomic::Ordering::AcqRel)
            && self.last == keys
        {
            return;
        }
        let mut tree = Tree::new();
        for (page, key) in browser.tabs.values().zip(&keys) {
            tree.documents.push(key.epoch);
            let title = page.title();
            let start = tree.nodes.len();
            page.with_dom(|d| mapping::document(&mut tree, d, key.url.clone(), title, key.focused));
            if let Content::Live(p) = &page.content {
                for i in start..tree.nodes.len() {
                    if tree.nodes[i].image.is_some()
                        && let Some(source) = tree.nodes[i].source
                    {
                        let parent = tree.nodes[i].parent.and_then(|p| tree.nodes[p].source);
                        let rect = |id| {
                            catpaw_web::agent::element_rect(p.state(), id)
                                .map(|(x, y, w, h)| {
                                    [
                                        x.round() as i32,
                                        y.round() as i32,
                                        w.round() as i32,
                                        h.round() as i32,
                                    ]
                                })
                                .unwrap_or_default()
                        };
                        if let Some(image) = &mut tree.nodes[i].image {
                            image.rect = rect(source);
                            if let Some(parent) = parent {
                                let [x, y, ..] = rect(parent);
                                image.parent = [x, y];
                            }
                        }
                    }
                    let node = &mut tree.nodes[i];
                    if node.attrs.get("tag").is_some_and(|tag| tag == "option")
                        && let Some(id) = node.source
                    {
                        if catpaw_web::agent::is_option_selected(p.state(), id) {
                            node.state |= tree::state::SELECTED;
                        } else {
                            node.state &= !tree::state::SELECTED;
                        }
                    }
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
    fn image_geometry_relations_and_implicit_roles_are_exposed() {
        let tree = sample(
            r#"<form id=plain></form><form id=named aria-label=Example></form>
          <details id=body><summary id=heading>Info</summary>description</details>
          <div lang="fr"><img alt="Wind" id=weather></div><output id=status>done</output>
          <div id=sep role=separator tabindex=0 aria-valuenow=33></div>
          <div id=other role=separator></div>"#,
        );
        let get = |name| &tree.nodes[id(&tree, name)];
        assert_eq!(get("plain").role, role::FORM);
        assert_eq!(get("named").role, role::LANDMARK);
        assert!(
            get("heading")
                .relations
                .contains(&(relation::DETAILS, vec![id(&tree, "body")]))
        );
        assert!(
            get("body")
                .relations
                .contains(&(relation::DETAILS_FOR, vec![id(&tree, "heading")]))
        );
        assert_eq!(
            get("status").attrs.get("container-live-role").unwrap(),
            "status"
        );
        assert_eq!(get("sep").attrs.get("valuenow").unwrap(), "33");
        assert!(get("sep").supports_range());
        assert!(!get("other").supports_range());
        let mut image = get("weather").image.clone().unwrap();
        assert_eq!(image.locale, "fr");
        image.rect = [31, 44, 80, 60];
        image.parent = [10, 20];
        assert_eq!(image.bounds(2), (21, 24, 80, 60));
        assert_eq!(image.bounds(1), (31, 44, 80, 60));
    }

    #[test]
    fn mathematical_table_reports_physical_cell_positions() {
        let tree = sample(
            "<math><mtable id=matrix><mtr><mtd id=left columnspan='2'><mn>1</mn></mtd><mtd id=right><mn>3</mn></mtd></mtr></mtable></math>",
        );
        let table = tree.nodes[id(&tree, "matrix")].table.as_ref().unwrap();
        assert_eq!((table.rows, table.columns), (1, 3));
        assert_eq!(
            tree.nodes[id(&tree, "left")].cell.as_ref().unwrap().columns,
            2
        );
        assert_eq!(
            tree.nodes[id(&tree, "right")].cell.as_ref().unwrap().column,
            2
        );
    }

    #[test]
    fn text_actions_use_character_offsets_and_bounded_utf8_input() {
        assert_eq!(actions::text_change("a🍇βc", "a🍇πc"), (2, "β", "π"));
        assert_eq!(actions::text_change("abc", "ab🎨c"), (2, "", "🎨"));
        assert_eq!(actions::text_change("紅色", "色"), (0, "紅", ""));
        let s = "a🍇β";
        let span = actions::text_span(s, 1, 2).unwrap();
        assert_eq!(&s[span], "🍇");
        assert_eq!(actions::text_span(s, 3, -1), Some(s.len()..s.len()));
        assert!(actions::text_span(s, 2, 1).is_none());
        assert!(actions::text_span(s, 4, 4).is_none());
        assert!(actions::text_span(s, -1, 1).is_none());
        assert_eq!(actions::input_prefix(s, 5), Some("a🍇"));
        assert_eq!(actions::input_prefix(s, 3), None);
        assert_eq!(actions::input_prefix(s, -1), Some(s));
    }

    #[test]
    fn selection_and_editing_use_the_document_owning_the_control() {
        let mut tree = sample(
            "<select id=pick multiple size=3><option>A</option><option selected>B</option><option>C</option></select><input id=edit><input readonly id=read><input type=password id=private>",
        );
        let pick = id(&tree, "pick");
        let b = tree.nodes[pick].children[1];
        assert_eq!(tree.selected(pick), vec![b]);
        assert!(tree.nodes[pick].selectable_container());
        assert!(tree.nodes[id(&tree, "edit")].editable());
        assert!(!tree.nodes[id(&tree, "read")].editable());
        assert!(!tree.nodes[id(&tree, "private")].editable());
        let handler: actions::Handler = Box::new(|_| true);
        assert_eq!(tree.epoch_at(pick), None);
        assert!(!tree.select(pick, "SelectChild", 2, &handler));
        tree.documents.push(17);
        assert_eq!(tree.epoch_at(pick), Some(17));
        assert!(!tree.select(pick, "SelectChild", -1, &handler));
        assert!(tree.select(pick, "SelectChild", 2, &handler));
        assert!(tree.select(pick, "DeselectSelectedChild", 0, &handler));
        assert!(!tree.select(pick, "DeselectSelectedChild", 1, &handler));
        assert!(!tree.replace_text(id(&tree, "read"), 0..0, "x", &handler));
        assert!(!tree.replace_text(id(&tree, "edit"), 1..2, "x", &handler));
        assert!(tree.replace_text(id(&tree, "edit"), 0..0, "x", &handler));
    }

    #[test]
    fn inactive_anchor_and_activatable_anchor_have_distinct_roles() {
        let tree =
            sample("<math><a id='inactive'>A</a><a id='active' onclick='void(0)'>B</a></math>");
        assert_eq!(tree.nodes[id(&tree, "inactive")].role, role::SECTION);
        assert_eq!(tree.nodes[id(&tree, "active")].role, role::LINK);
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
