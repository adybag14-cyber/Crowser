use super::*;
use catpaw_dom::{Attr, parse_html};
use catpaw_style::StyleOptions;

struct Page {
    dom: Dom,
    main: NodeId,
    styles: StyleEngine,
    fonts: StdArc<Mutex<Fonts>>,
    scroll: HashMap<NodeId, (f32, f32)>,
}

impl Page {
    fn new(html: &str, css: &str) -> Self {
        let dom = parse_html(
            &format!("<!doctype html><main id=list>{html}</main>"),
            &Default::default(),
        )
        .dom;
        let main = dom
            .traverse(dom.document())
            .find(|&n| dom.is_html_element(n, "main"))
            .unwrap();
        let mut styles = StyleEngine::new(&StyleOptions::default());
        styles.set_author_stylesheets(&[(1, css)]);
        styles.restyle(&dom);
        styles.take_restyled();
        Self {
            dom,
            main,
            styles,
            fonts: StdArc::new(Mutex::new(Fonts::new())),
            scroll: HashMap::new(),
        }
    }

    fn input(&self) -> BuildInput<'_> {
        BuildInput {
            dom: &self.dom,
            styles: &self.styles,
            fonts: &self.fonts,
            image_size: &|_| None,
            viewport: Viewport {
                width: 800.,
                height: 600.,
            },
            window_scroll: (0., 0.),
            scroll_offsets: &self.scroll,
        }
    }

    fn rows(&self) -> Vec<NodeId> {
        self.dom.child_elements(self.main).collect()
    }

    fn attr(&mut self, id: NodeId, key: &str, value: &str) {
        self.dom
            .element_mut(id)
            .unwrap()
            .set_attr(Attr::html(key, "").name, value);
    }
}

impl Page {
    fn update(&mut self, tree: &mut LayoutTree, since: u64) -> bool {
        self.styles.restyle(&self.dom);
        let dirty = self.styles.take_restyled();
        let state = ContainmentState::default();
        !dirty.full
            && (tree.update_flow_text(&self.input(), &state, since, &dirty.elements)
                || tree.update_box_styles(&self.input(), &state, since, &dirty.elements))
    }

    fn check(&self, tree: &LayoutTree) {
        let fresh = LayoutTree::build(self.input());
        assert_eq!(tree.len(), fresh.len());
        for node in self.dom.traverse(self.dom.document()) {
            assert_eq!(
                tree.bounding_rect(&self.dom, node),
                fresh.bounding_rect(&self.dom, node)
            );
            if let Some(id) = fresh.box_of(node) {
                let old = tree.box_of(node).unwrap();
                assert_eq!(tree.boxes[old].layout, fresh.boxes[id].layout, "{node:?}");
                let order = |t: &LayoutTree, id| {
                    t.paint_order(id)
                        .iter()
                        .map(|&child| t.get(child).node)
                        .collect::<Vec<_>>()
                };
                assert_eq!(order(tree, old), order(&fresh, id));
            }
        }
    }
}

#[test]
fn remove_restore_and_move_keep_block_subtrees() {
    let mut page = Page::new(
        "<div><b>one</b></div><div><span>two</span></div><div><p>three</p></div>",
        "div {position:relative; margin:7px 0 11px} p {margin:-3px 0 6px} b,span {margin:0 6px}",
    );
    let mut tree = LayoutTree::build(page.input());
    let rows = page.rows();
    let nested = page.dom.first_child(rows[2]).unwrap();
    let old_box = tree.box_of(nested).unwrap();
    let span = page.dom.first_child(rows[1]).unwrap();
    let text = page.dom.first_child(span).unwrap();
    let since = page.dom.version();
    page.dom.detach(rows[1]);
    assert!(page.update(&mut tree, since));
    assert_eq!(tree.reused().reshaped, 0);
    assert_eq!(tree.reused().shaped, 2);
    assert_eq!(tree.reused().laid_out, 3);
    assert!(tree.box_of(rows[1]).is_none());
    for n in [span, text] {
        assert!(tree.inline_container(n).is_none());
        assert!(tree.inline_style(n).is_none());
    }
    page.check(&tree);

    let since = page.dom.version();
    page.dom.node_mut(text).kind = catpaw_dom::NodeKind::Text("changed".into());
    page.dom.insert_before(page.main, rows[1], Some(rows[2]));
    assert!(page.update(&mut tree, since));
    assert_eq!(tree.reused().reshaped, 1);
    assert_eq!(tree.reused().shaped, 2);
    assert_eq!(tree.reused().laid_out, 3);
    assert_eq!(tree.inline_container(text), tree.box_of(rows[1]));
    page.check(&tree);

    let since = page.dom.version();
    page.dom.insert_before(page.main, rows[2], Some(rows[0]));
    assert!(page.update(&mut tree, since));
    assert_eq!(tree.reused().reshaped, 0);
    assert_eq!(tree.reused().laid_out, 4);
    assert_eq!(tree.box_of(nested), Some(old_box));
    page.check(&tree);
}

#[test]
fn mixed_edits_retire_freed_owners_and_build_new_descendants() {
    let mut page = Page::new(
        "<div>one</div> <div>two</div><div>three</div>",
        "div {height:20px}",
    );
    let mut tree = LayoutTree::build(page.input());
    let rows = page.rows();
    let text = page.dom.first_child(rows[0]).unwrap();
    let since = page.dom.version();
    page.dom.remove_subtree(rows[0]);
    let div = page.dom.create_html_element("div", vec![]);
    let span = page.dom.create_html_element("span", vec![]);
    let new_text = page.dom.create_text("four");
    page.dom.append_child(span, new_text);
    page.dom.append_child(div, span);
    page.dom.insert_before(page.main, div, Some(rows[2]));
    page.dom.append_child(page.main, rows[1]);
    assert!(page.update(&mut tree, since));
    assert!(tree.inline_container(text).is_none());
    assert_eq!(tree.inline_container(new_text), tree.box_of(div));
    assert_eq!(tree.reused().reshaped, 1);
    assert_eq!(tree.reused().shaped, 2);
    page.check(&tree);
}

#[test]
fn structural_or_float_dependencies_fall_back_before_mutation() {
    for css in [
        "div:nth-child(odd){height:40px}",
        "div:last-child{height:50px}",
        ".first + div {width:80px}",
        ".first ~ div {padding:2px}",
        "div {float:left}",
        ".new {float:right}",
        ".new::before {content:'+'}",
        "main:has(.new) {width:100px}",
    ] {
        let mut page = Page::new("<div class=first>A</div><div>B</div><div>C</div>", css);
        let mut tree = LayoutTree::build(page.input());
        let rows = page.rows();
        let before = tree.children(tree.box_of(page.main).unwrap()).to_vec();
        let since = page.dom.version();
        page.dom.detach(rows[0]);
        let new = page
            .dom
            .create_html_element("div", vec![Attr::html("class", "new")]);
        page.dom.append_child(page.main, new);
        assert!(!page.update(&mut tree, since), "{css}");
        assert_eq!(tree.children(tree.box_of(page.main).unwrap()), before);
        page.check(&LayoutTree::rebuild(tree, page.input()));
    }
}

#[test]
fn height_only_keeps_lines_and_updates_overflow_but_width_rewraps() {
    let mut page = Page::new(
        "<div>some long words</div><div>more words</div>",
        "div {font:12px/14px sans-serif; height:18px} .compact div {height:9px} .narrow div {width:37px}",
    );
    let mut tree = LayoutTree::build(page.input());
    for class in ["compact", "", "narrow"] {
        let since = page.dom.version();
        page.attr(page.main, "class", class);
        assert!(page.update(&mut tree, since));
        assert_eq!(tree.reused().reshaped, 0);
        assert_eq!(
            tree.reused().kept_lines,
            if class == "narrow" { 0 } else { 2 }
        );
        page.check(&tree);
    }
}

#[test]
fn height_toggles_match_fresh_layout_and_drop_stale_geometry() {
    let mut page = Page::new(
        &"<div>two words</div>".repeat(80),
        "main {width:160px;position:relative} div {font:12px/14px sans-serif;height:18px;margin:-2px 0 5px}
         .compact div {height:9px} .narrow div {width:32px;height:9px}
         .mixed div:nth-child(even) {height:21px}",
    );
    let mut tree = LayoutTree::build(page.input());
    for (step, class) in [
        "compact", "", "compact", "mixed", "", "narrow", "compact", "",
    ]
    .into_iter()
    .enumerate()
    {
        let since = page.dom.version();
        page.attr(page.main, "class", class);
        assert!(page.update(&mut tree, since));
        if matches!(step, 1 | 2) {
            assert_eq!(tree.reused().laid_out, tree.boxes.len());
        }
        if class == "narrow" {
            assert!(tree.previous_heights.is_none());
        }
        page.check(&tree);
    }
    assert!(tree.previous_heights.is_some());
    let since = page.dom.version();
    let first = page.rows()[0];
    page.dom.detach(first);
    // Structural selectors may force a full rebuild on removal.
    if !page.update(&mut tree, since) {
        tree = LayoutTree::rebuild(tree, page.input());
    }
    page.check(&tree);
    let since = page.dom.version();
    page.attr(page.main, "class", "compact");
    assert!(page.update(&mut tree, since));
    page.check(&tree);
}

#[test]
fn resize_empty_block_beside_atomic_button_and_list_markers() {
    let mut page = Page::new(
        "<p>Plot <strong>trees</strong></p><div id=box></div><button>Count</button><section><li>entry</li></section>",
        "#box {height:80px; width:240px}",
    );
    let mut tree = LayoutTree::build(page.input());
    let node = page
        .dom
        .traverse(page.dom.document())
        .find(|&n| page.dom.attr(n, "id") == Some("box"))
        .unwrap();
    let since = page.dom.version();
    page.attr(node, "style", "width:300px");
    assert!(page.update(&mut tree, since));
    assert_eq!(tree.reused().reshaped, 0);
    assert_eq!(tree.bounding_rect(&page.dom, node).unwrap().width, 300.);
    page.check(&tree);
}

#[test]
fn rebuilt_spans_rebind_only_identical_runs() {
    let mut page = Page::new(
        "<div><b>one</b><span>text</span></div><div>kept</div>",
        "span {margin-left:7px}.different b {font-size:36px}",
    );
    let mut tree = LayoutTree::build(page.input());
    for change_font in [false, true] {
        let since = page.dom.version();
        let old = page.rows()[0];
        page.dom.detach(old);
        assert!(page.update(&mut tree, since));
        let since = page.dom.version();
        let new = page.dom.create_html_element("div", vec![]);
        if change_font {
            page.attr(new, "class", "different");
        }
        for (tag, value) in [("b", "one"), ("span", "text")] {
            let el = page.dom.create_html_element(tag, vec![]);
            let text = page.dom.create_text(value);
            page.dom.append_child(el, text);
            page.dom.append_child(new, el);
        }
        page.dom
            .insert_before(page.main, new, page.rows().first().copied());
        assert!(page.update(&mut tree, since));
        assert_eq!(tree.reused().reshaped, usize::from(change_font));
        assert_eq!(tree.reused().laid_out, 1);
        let id = tree.box_of(new).unwrap();
        for style in tree.inline_layout(id).unwrap().styles() {
            let owner = LayoutTree::node_of_brush(style.brush);
            assert!(page.dom.traverse(new).any(|n| n == owner));
        }
        page.check(&tree);
    }
}

#[test]
fn thousand_row_fragment_shapes_only_new_content() {
    use std::{cell::RefCell, rc::Rc};
    let mut page = Page::new("", "main>div{height:18px;line-height:14px} body{margin:0}");
    let mut tree = LayoutTree::build(page.input());
    let markup = (0..1000)
        .map(|i| format!("<div class=\"row\" data-i=\"{i}\">Item {i}</div>"))
        .collect::<String>();
    let since = page.dom.version();
    let dom = Rc::new(RefCell::new(page.dom));
    let fragment = catpaw_dom::parse_fragment_into(&dom, &markup, page.main, true);
    page.dom = Rc::into_inner(dom).unwrap().into_inner();
    page.dom.reparent_children(fragment, page.main);
    assert!(page.update(&mut tree, since));
    let rows = page.rows();
    assert_eq!(rows.len(), 1000);
    assert_eq!(tree.reused().reshaped, 1000);

    let since = page.dom.version();
    for &row in rows.iter().skip(1).step_by(3) {
        page.dom.detach(row);
    }
    assert!(page.update(&mut tree, since));
    assert_eq!((tree.reused().laid_out, tree.reused().reshaped), (667, 0));
    assert_eq!(
        tree.border_box(tree.box_of(page.main).unwrap()).height,
        667. * 18.
    );

    let since = page.dom.version();
    for i in (1..1000).step_by(3) {
        let row = page.dom.create_html_element("div", vec![]);
        let text = page.dom.create_text(format!("New item {i}"));
        page.dom.append_child(row, text);
        page.dom.insert_before(page.main, row, Some(rows[i + 1]));
    }
    assert!(page.update(&mut tree, since));
    assert_eq!((tree.reused().laid_out, tree.reused().reshaped), (667, 333));

    let since = page.dom.version();
    for row in page.rows().into_iter().take(182) {
        page.dom.append_child(page.main, row);
    }
    assert!(page.update(&mut tree, since));
    assert_eq!((tree.reused().laid_out, tree.reused().reshaped), (1000, 0));
    for (i, row) in page.rows().into_iter().enumerate() {
        assert_eq!(tree.border_box(tree.box_of(row).unwrap()).y, i as f32 * 18.);
    }
}

#[test]
fn replace_text_blocks_rebinds_owners_and_rechecks_overflow() {
    let mut page = Page::new(
        "<div>one</div><div>two</div><div>three</div>",
        "main {width:90px} div {font:14px/18px sans-serif; padding:2px; margin:1px}",
    );
    let mut tree = LayoutTree::build(page.input());
    for (i, values) in [
        ["two", "three", "four"],
        ["four", "two", "five"],
        ["five", "four", "long long long long long long long"],
        ["short", "short", "four"],
    ]
    .into_iter()
    .enumerate()
    {
        let since = page.dom.version();
        let old = page.rows();
        for &row in &old {
            page.dom.detach(row);
        }
        for value in values {
            let row = page.dom.create_html_element("div", vec![]);
            let text = page.dom.create_text(value);
            page.dom.append_child(row, text);
            page.dom.append_child(page.main, row);
        }
        assert!(page.update(&mut tree, since));
        if i < 2 {
            assert_eq!(tree.reused().kept_records, 2);
            assert_eq!(tree.reused().laid_out, tree.len() - 1);
        }
        for row in old {
            assert!(tree.box_of(row).is_none());
            assert!(
                tree.inline_container(page.dom.first_child(row).unwrap())
                    .is_none()
            );
        }
        page.check(&tree);
    }
}
