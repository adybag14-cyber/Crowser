//! Map exposed HTML and ARIA semantics to Linux platform roles.
use super::tree::role;
use crate::{browser::role_of, read::tag};
use catpaw_dom::{Dom, NodeId};

pub(super) fn platform_role(d: &Dom, n: NodeId) -> (u32, &str) {
    let attr = |key: &str| d.attr(n, key);
    let has = |key: &str| attr(key).is_some();
    let name = tag(d, n);
    if let Some(explicit) = attr("role") {
        for token in explicit.split_ascii_whitespace() {
            if matches!(token, "listbox" | "option")
                && d.ancestors(n)
                    .any(|p| d.attr(p, "role") == Some("combobox"))
            {
                return (
                    if token == "option" {
                        role::MENU_ITEM
                    } else {
                        role::MENU
                    },
                    token,
                );
            }
            if let Some(value) = aria_role(
                token,
                matches!(attr("aria-pressed"), Some("false" | "true" | "mixed")),
            ) {
                return (value, token);
            }
        }
    }
    match name {
        "a" | "area"
            if has("href") || attr("onclick").is_some_and(|code| !code.trim().is_empty()) =>
        {
            (role::LINK, "link")
        }
        "a" | "area" => (role::SECTION, "generic"),
        "img" if has("usemap") => (role::IMAGE_MAP, "img"),
        "img" | "svg" => (role::IMAGE, "img"),
        "canvas" => (role::CANVAS, ""),
        "select"
            if has("multiple")
                || attr("size")
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|v| v > 1) =>
        {
            (role::LIST_BOX, "listbox")
        }
        "select" => (role::COMBO_BOX, "combobox"),
        "optgroup" => (role::PANEL, "group"),
        "option" => (role::LIST_ITEM, "option"),
        "button" if matches!(attr("aria-pressed"), Some("false" | "true" | "mixed")) => {
            (role::TOGGLE_BUTTON, "button")
        }
        "button" => (role::PUSH_BUTTON, "button"),
        "input" => match attr("type").unwrap_or("text").to_ascii_lowercase().as_str() {
            "checkbox" => (role::CHECK_BOX, "checkbox"),
            "radio" => (role::RADIO_BUTTON, "radio"),
            "range" => (role::SLIDER, "slider"),
            "password" => (role::PASSWORD_TEXT, ""),
            "number" => (role::SPIN_BUTTON, "spinbutton"),
            "button" | "submit" | "reset" | "image" => (role::PUSH_BUTTON, "button"),
            "file" => (role::PUSH_BUTTON, ""),
            "color" => (role::COLOR_CHOOSER, ""),
            "date" | "time" | "month" | "week" | "datetime-local" => (role::DATE_EDITOR, ""),
            "search" if !has("list") => (role::ENTRY, "searchbox"),
            _ if has("list") => (role::COMBO_BOX, "combobox"),
            _ => (role::ENTRY, "textbox"),
        },
        "textarea" => (role::ENTRY, "textbox"),
        "hr" => (role::SEPARATOR, "separator"),
        "audio" => (role::AUDIO, ""),
        "video" => (role::VIDEO, ""),
        "label" | "legend" => (role::LABEL, ""),
        "ol" | "ul" | "menu" => (role::LIST, "list"),
        "li" => (role::LIST_ITEM, "listitem"),
        "dl" => (role::DESCRIPTION_LIST, ""),
        "dt" => (role::DESCRIPTION_TERM, "term"),
        "dd" => (role::DESCRIPTION_VALUE, "definition"),
        "table" => (role::TABLE, "table"),
        "tr" => (role::TABLE_ROW, "row"),
        "td" => (role::TABLE_CELL, "cell"),
        "th" if matches!(attr("scope"), Some("row" | "rowgroup")) => {
            (role::ROW_HEADER, "rowheader")
        }
        "th" => (role::COLUMN_HEADER, "columnheader"),
        "caption" | "figcaption" => (role::CAPTION, "caption"),
        "output" => (role::STATUS_BAR, "status"),
        "progress" => (role::PROGRESS_BAR, "progressbar"),
        "meter" => (role::LEVEL_BAR, "meter"),
        "dialog" => (role::DIALOG, "dialog"),
        "summary" => (role::TOGGLE_BUTTON, "button"),
        "details" | "fieldset" | "hgroup" => (role::PANEL, "group"),
        "address" => (role::PANEL, "group"),
        "b" | "bdi" | "bdo" | "i" | "q" | "samp" | "small" | "u" => (role::SECTION, "generic"),
        "abbr" | "cite" | "kbd" | "ruby" | "annotation" | "var" | "mi" | "mn" | "mo" | "ms"
        | "mtext" => (role::STATIC, ""),
        "form"
            if !["aria-label", "aria-labelledby", "title"]
                .iter()
                .any(|name| attr(name).is_some_and(|v| !v.trim().is_empty())) =>
        {
            (role::FORM, "")
        }
        "form" => (role::LANDMARK, "form"),
        "mtable" => (role::TABLE, ""),
        "mtr" | "mlabeledtr" => (role::TABLE_ROW, ""),
        "mtd" => (role::TABLE_CELL, ""),
        "aside"
            if !has("aria-label")
                && !has("aria-labelledby")
                && !has("title")
                && d.ancestors(n).any(|p| {
                    matches!(tag(d, p), "main" | "article" | "section" | "aside" | "nav")
                }) =>
        {
            (role::SECTION, "generic")
        }
        "aside" => (role::LANDMARK, "complementary"),
        "thead" | "tbody" | "tfoot" => (role::PANEL, "rowgroup"),
        "datalist" => (role::LIST_BOX, "listbox"),
        "s" => (role::CONTENT_DELETION, "deletion"),
        "iframe" => (role::INTERNAL_FRAME, ""),
        "search" => (role::LANDMARK, "search"),
        "header" | "footer" => {
            let section = d
                .ancestors(n)
                .any(|p| matches!(tag(d, p), "main" | "article" | "section" | "aside" | "nav"));
            match (name, section) {
                ("header", true) => (role::HEADER, "sectionheader"),
                (_, true) => (role::FOOTER, "sectionfooter"),
                ("header", false) => (role::LANDMARK, "banner"),
                _ => (role::LANDMARK, "contentinfo"),
            }
        }
        "section" if has("aria-label") || has("aria-labelledby") || has("title") => {
            (role::LANDMARK, "region")
        }
        "section" => (role::SECTION, "generic"),
        "figure" => (role::PANEL, "figure"),
        "blockquote" => (role::BLOCK_QUOTE, "blockquote"),
        "math" => (role::MATH, "math"),
        "mfrac" => (role::MATH_FRACTION, ""),
        "msqrt" | "mroot" => (role::MATH_ROOT, ""),
        "sub" => (role::SUBSCRIPT, "subscript"),
        "sup" => (role::SUPERSCRIPT, "superscript"),
        "del" => (role::CONTENT_DELETION, "deletion"),
        "ins" => (role::CONTENT_INSERTION, "insertion"),
        "mark" => (role::MARK, "mark"),
        "dfn" => (role::DESCRIPTION_TERM, "term"),
        "code" => (role::STATIC, "code"),
        "strong" => (role::STATIC, "strong"),
        "em" => (role::STATIC, "emphasis"),
        "time" => (role::STATIC, "time"),
        "object" | "embed" => (role::EMBEDDED, ""),
        _ => {
            let token = role_of(d, n);
            (
                aria_role(
                    token,
                    matches!(attr("aria-pressed"), Some("false" | "true" | "mixed")),
                )
                .unwrap_or(role::SECTION),
                token,
            )
        }
    }
}

fn aria_role(token: &str, toggle: bool) -> Option<u32> {
    Some(match token.to_ascii_lowercase().as_str() {
        "button" if toggle => role::TOGGLE_BUTTON,
        "button" => role::PUSH_BUTTON,
        "checkbox" => role::CHECK_BOX,
        "switch" => role::TOGGLE_BUTTON,
        "radio" => role::RADIO_BUTTON,
        "toolbar" => role::TOOL_BAR,
        "tablist" => role::PAGE_TAB_LIST,
        "tab" => role::PAGE_TAB,
        "tabpanel" => role::SCROLL_PANE,
        "figure" => role::PANEL,
        "menu" => role::MENU,
        "menubar" => role::MENU_BAR,
        "menuitem" => role::MENU_ITEM,
        "menuitemcheckbox" => role::CHECK_MENU_ITEM,
        "menuitemradio" => role::RADIO_MENU_ITEM,
        "tooltip" => role::TOOL_TIP,
        "slider" => role::SLIDER,
        "spinbutton" => role::SPIN_BUTTON,
        "textbox" | "searchbox" => role::ENTRY,
        "separator" => role::SEPARATOR,
        "status" => role::STATUS_BAR,
        "scrollbar" => role::SCROLL_BAR,
        "list" => role::LIST,
        "listbox" => role::LIST_BOX,
        "listitem" | "option" => role::LIST_ITEM,
        "combobox" => role::COMBO_BOX,
        "tree" => role::TREE,
        "treeitem" => role::TREE_ITEM,
        "treegrid" => role::TREE_TABLE,
        "table" | "grid" => role::TABLE,
        "row" => role::TABLE_ROW,
        "cell" | "gridcell" => role::TABLE_CELL,
        "rowheader" => role::ROW_HEADER,
        "columnheader" => role::COLUMN_HEADER,
        "caption" => role::CAPTION,
        "heading" => role::HEADING,
        "link" => role::LINK,
        "doc-noteref" | "doc-backlink" | "doc-biblioref" | "doc-glossref" => role::LINK,
        "img" | "image" => role::IMAGE,
        "application" => role::EMBEDDED,
        "document" => role::DOCUMENT_FRAME,
        "alert" => role::NOTIFICATION,
        "alertdialog" => role::ALERT,
        "dialog" => role::DIALOG,
        "group" | "radiogroup" => role::PANEL,
        "progressbar" => role::PROGRESS_BAR,
        "meter" => role::LEVEL_BAR,
        "math" => role::MATH,
        "timer" => role::TIMER,
        "log" => role::LOG,
        "marquee" => role::MARQUEE,
        "article" => role::ARTICLE,
        "paragraph" => role::PARAGRAPH,
        "form" => role::LANDMARK,
        "mark" => role::MARK,
        "blockquote" => role::BLOCK_QUOTE,
        "deletion" => role::CONTENT_DELETION,
        "insertion" => role::CONTENT_INSERTION,
        "subscript" => role::SUBSCRIPT,
        "superscript" => role::SUPERSCRIPT,
        "search" | "region" | "complementary" | "banner" | "contentinfo" | "navigation"
        | "main" => role::LANDMARK,
        "comment" => role::COMMENT,
        "suggestion" => role::SUGGESTION,
        "definition" => role::DESCRIPTION_VALUE,
        "term" => role::DESCRIPTION_TERM,
        "note" => role::COMMENT,
        "directory" => role::LIST,
        "sectionheader" => role::HEADER,
        "sectionfooter" => role::FOOTER,
        "rowgroup" | "feed" => role::PANEL,
        "time" | "emphasis" | "strong" | "code" => role::STATIC,
        "generic" | "associationlist" => role::SECTION,
        _ => return None,
    })
}
