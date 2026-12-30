//! Immutable accessibility snapshots. No JS, layout or browser handles
//! cross to the AT-SPI event thread.
use super::table::{Cell, Table};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) source: Option<catpaw_dom::NodeId>,
    pub(super) image: Option<Box<Image>>,
    pub(super) link: Option<String>,
    pub(super) text: Option<String>,
    pub(super) table: Option<Box<Table>>,
    pub(super) cell: Option<Box<Cell>>,
    pub(super) parent: Option<usize>,
    pub(super) position: i32,
    pub(super) children: Vec<usize>,
    pub(super) role: u32,
    pub(super) name: String,
    pub(super) description: String,
    pub(super) attrs: BTreeMap<String, String>,
    pub(super) state: u64,
    pub(super) relations: Vec<(u32, Vec<usize>)>,
    pub(super) document: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Image {
    pub(super) rect: [i32; 4],
    pub(super) parent: [i32; 2],
    pub(super) locale: String,
}
impl Image {
    pub(super) fn bounds(&self, coords: u32) -> (i32, i32, i32, i32) {
        let [x, y, w, h] = self.rect;
        if coords == 2 {
            (
                x.saturating_sub(self.parent[0]),
                y.saturating_sub(self.parent[1]),
                w,
                h,
            )
        } else {
            (x, y, w, h)
        }
    }
}

impl Node {
    pub(super) fn new(role: u32, name: String) -> Self {
        Self {
            source: None,
            image: None,
            link: None,
            text: None,
            table: None,
            cell: None,
            parent: None,
            position: -1,
            children: Vec::new(),
            role,
            name,
            description: String::new(),
            attrs: BTreeMap::new(),
            state: state::ENABLED | state::SENSITIVE | state::SHOWING | state::VISIBLE,
            relations: Vec::new(),
            document: None,
        }
    }
    pub(super) fn interfaces(&self) -> Vec<&'static str> {
        let mut result = vec!["org.a11y.atspi.Accessible"];
        if self.parent.is_none() {
            result.push("org.a11y.atspi.Application")
        }
        if self.document.is_some() {
            result.push("org.a11y.atspi.Document")
        }
        if self.editable() {
            result.push("org.a11y.atspi.EditableText")
        }
        if self.selectable_container() {
            result.push("org.a11y.atspi.Selection")
        }
        if self.text.is_some() {
            result.push("org.a11y.atspi.Text")
        }
        if self.role == role::LINK {
            result.push("org.a11y.atspi.Hyperlink")
        }
        if self.image.is_some() {
            result.push("org.a11y.atspi.Image")
        }
        if self.supports_range() {
            result.push("org.a11y.atspi.Value")
        }
        if self.table.is_some() {
            result.push("org.a11y.atspi.Table")
        }
        if self.cell.is_some() {
            result.push("org.a11y.atspi.TableCell")
        }
        result
    }
    pub(super) fn editable(&self) -> bool {
        self.text.is_some()
            && self.role != role::PASSWORD_TEXT
            && self.state & state::EDITABLE != 0
            && self.state & state::READ_ONLY == 0
            && self.state & state::ENABLED != 0
    }
    pub(super) fn selectable_container(&self) -> bool {
        matches!(
            self.role,
            role::LIST_BOX
                | role::PAGE_TAB_LIST
                | role::MENU
                | role::MENU_BAR
                | role::TREE
                | role::TREE_TABLE
        ) || (self.role == role::TABLE && self.attrs.get("xml-roles").is_some_and(|s| s == "grid"))
    }
    pub(super) fn supports_range(&self) -> bool {
        matches!(
            self.role,
            role::SLIDER
                | role::SPIN_BUTTON
                | role::PROGRESS_BAR
                | role::SCROLL_BAR
                | role::LEVEL_BAR
        ) || self.role == role::SEPARATOR && self.state & state::FOCUSABLE != 0
    }
    pub(super) fn states(&self) -> Vec<u32> {
        vec![self.state as u32, (self.state >> 32) as u32]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tree {
    pub(super) nodes: Vec<Node>,
    pub(super) documents: Vec<u64>,
}
impl Tree {
    pub(super) fn new() -> Self {
        Self {
            nodes: vec![Node::new(role::APPLICATION, "Crowser".to_owned())],
            documents: Vec::new(),
        }
    }
    pub(super) fn push(&mut self, parent: usize, mut node: Node) -> usize {
        let id = self.nodes.len();
        node.parent = Some(parent);
        node.position = self.nodes[parent].children.len() as i32;
        self.nodes[parent].children.push(id);
        self.nodes.push(node);
        id
    }
}

// Numeric values from the AT-SPI role enumeration.
pub(super) mod role {
    pub(crate) const ALERT: u32 = 2;
    pub(crate) const NOTIFICATION: u32 = 101;
    pub(crate) const CANVAS: u32 = 6;
    pub(crate) const CHECK_BOX: u32 = 7;
    pub(crate) const CHECK_MENU_ITEM: u32 = 8;
    pub(crate) const COLOR_CHOOSER: u32 = 9;
    pub(crate) const COMBO_BOX: u32 = 11;
    pub(crate) const DATE_EDITOR: u32 = 12;
    pub(crate) const DIALOG: u32 = 16;
    pub(crate) const FRAME: u32 = 23;
    pub(crate) const IMAGE: u32 = 27;
    pub(crate) const LABEL: u32 = 29;
    pub(crate) const LIST: u32 = 31;
    pub(crate) const LIST_ITEM: u32 = 32;
    pub(crate) const MENU: u32 = 33;
    pub(crate) const MENU_BAR: u32 = 34;
    pub(crate) const MENU_ITEM: u32 = 35;
    pub(crate) const PAGE_TAB: u32 = 37;
    pub(crate) const PAGE_TAB_LIST: u32 = 38;
    pub(crate) const PANEL: u32 = 39;
    pub(crate) const PASSWORD_TEXT: u32 = 40;
    pub(crate) const PROGRESS_BAR: u32 = 42;
    pub(crate) const PUSH_BUTTON: u32 = 43;
    pub(crate) const RADIO_BUTTON: u32 = 44;
    pub(crate) const RADIO_MENU_ITEM: u32 = 45;
    pub(crate) const SCROLL_BAR: u32 = 48;
    pub(crate) const SEPARATOR: u32 = 50;
    pub(crate) const SLIDER: u32 = 51;
    pub(crate) const SPIN_BUTTON: u32 = 52;
    pub(crate) const STATUS_BAR: u32 = 54;
    pub(crate) const TABLE: u32 = 55;
    pub(crate) const TABLE_CELL: u32 = 56;
    pub(crate) const COLUMN_HEADER: u32 = 10;
    pub(crate) const ROW_HEADER: u32 = 47;
    pub(crate) const TOGGLE_BUTTON: u32 = 62;
    pub(crate) const TOOL_BAR: u32 = 63;
    pub(crate) const TOOL_TIP: u32 = 64;
    pub(crate) const TREE: u32 = 65;
    pub(crate) const TREE_TABLE: u32 = 66;
    pub(crate) const PARAGRAPH: u32 = 73;
    pub(crate) const APPLICATION: u32 = 75;
    pub(crate) const EMBEDDED: u32 = 78;
    pub(crate) const ENTRY: u32 = 79;
    pub(crate) const CAPTION: u32 = 81;
    pub(crate) const DOCUMENT_FRAME: u32 = 82;
    pub(crate) const HEADING: u32 = 83;
    pub(crate) const SECTION: u32 = 85;
    pub(crate) const INTERNAL_FRAME: u32 = 28;
    pub(crate) const FORM: u32 = 87;
    pub(crate) const LINK: u32 = 88;
    pub(crate) const TABLE_ROW: u32 = 90;
    pub(crate) const TREE_ITEM: u32 = 91;
    pub(crate) const DOCUMENT_WEB: u32 = 95;
    pub(crate) const COMMENT: u32 = 97;
    pub(crate) const LIST_BOX: u32 = 98;
    pub(crate) const SCROLL_PANE: u32 = 49;
    pub(crate) const IMAGE_MAP: u32 = 100;
    pub(crate) const LEVEL_BAR: u32 = 103;
    pub(crate) const BLOCK_QUOTE: u32 = 105;
    pub(crate) const AUDIO: u32 = 106;
    pub(crate) const VIDEO: u32 = 107;
    pub(crate) const HEADER: u32 = 71;
    pub(crate) const FOOTER: u32 = 72;
    pub(crate) const ARTICLE: u32 = 109;
    pub(crate) const LANDMARK: u32 = 110;
    pub(crate) const LOG: u32 = 111;
    pub(crate) const MARQUEE: u32 = 112;
    pub(crate) const MATH: u32 = 113;
    pub(crate) const TIMER: u32 = 115;
    pub(crate) const STATIC: u32 = 116;
    pub(crate) const MATH_FRACTION: u32 = 117;
    pub(crate) const MATH_ROOT: u32 = 118;
    pub(crate) const SUBSCRIPT: u32 = 119;
    pub(crate) const SUPERSCRIPT: u32 = 120;
    pub(crate) const DESCRIPTION_LIST: u32 = 121;
    pub(crate) const DESCRIPTION_TERM: u32 = 122;
    pub(crate) const DESCRIPTION_VALUE: u32 = 123;
    pub(crate) const CONTENT_DELETION: u32 = 125;
    pub(crate) const CONTENT_INSERTION: u32 = 126;
    pub(crate) const MARK: u32 = 127;
    pub(crate) const SUGGESTION: u32 = 128;
}
// Numeric values from the AT-SPI state bit enumeration.
pub(super) mod state {
    pub(crate) const BUSY: u64 = 1 << 3;
    pub(crate) const CHECKED: u64 = 1 << 4;
    pub(crate) const COLLAPSED: u64 = 1 << 5;
    pub(crate) const EDITABLE: u64 = 1 << 7;
    pub(crate) const ACTIVE: u64 = 1 << 1;
    pub(crate) const ENABLED: u64 = 1 << 8;
    pub(crate) const EXPANDABLE: u64 = 1 << 9;
    pub(crate) const EXPANDED: u64 = 1 << 10;
    pub(crate) const FOCUSABLE: u64 = 1 << 11;
    pub(crate) const FOCUSED: u64 = 1 << 12;
    pub(crate) const HORIZONTAL: u64 = 1 << 14;
    pub(crate) const MODAL: u64 = 1 << 16;
    pub(crate) const MULTI_LINE: u64 = 1 << 17;
    pub(crate) const MULTISELECTABLE: u64 = 1 << 18;
    pub(crate) const PRESSED: u64 = 1 << 20;
    pub(crate) const SELECTABLE: u64 = 1 << 22;
    pub(crate) const SELECTED: u64 = 1 << 23;
    pub(crate) const SENSITIVE: u64 = 1 << 24;
    pub(crate) const SHOWING: u64 = 1 << 25;
    pub(crate) const SINGLE_LINE: u64 = 1 << 26;
    pub(crate) const VERTICAL: u64 = 1 << 29;
    pub(crate) const VISIBLE: u64 = 1 << 30;
    pub(crate) const INDETERMINATE: u64 = 1 << 32;
    pub(crate) const REQUIRED: u64 = 1 << 33;
    pub(crate) const INVALID_ENTRY: u64 = 1 << 36;
    pub(crate) const SUPPORTS_AUTOCOMPLETION: u64 = 1 << 37;
    pub(crate) const SELECTABLE_TEXT: u64 = 1 << 38;
    pub(crate) const CHECKABLE: u64 = 1 << 41;
    pub(crate) const HAS_POPUP: u64 = 1 << 42;
    pub(crate) const READ_ONLY: u64 = 1 << 43;
}
// Numeric values from the AT-SPI relation enumeration.
pub(super) mod relation {
    pub(crate) const LABEL_FOR: u32 = 1;
    pub(crate) const LABELLED_BY: u32 = 2;
    pub(crate) const CONTROLLER_FOR: u32 = 3;
    pub(crate) const CONTROLLED_BY: u32 = 4;
    pub(crate) const FLOWS_TO: u32 = 10;
    pub(crate) const FLOWS_FROM: u32 = 11;
    pub(crate) const DESCRIPTION_FOR: u32 = 17;
    pub(crate) const DESCRIBED_BY: u32 = 18;
    pub(crate) const DETAILS: u32 = 19;
    pub(crate) const DETAILS_FOR: u32 = 20;
    pub(crate) const ERROR_MESSAGE: u32 = 21;
    pub(crate) const ERROR_FOR: u32 = 22;
}
