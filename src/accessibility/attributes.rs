//! States and object attributes for the Linux accessibility tree.
use super::tree::{Node, role, state};
use crate::read::tag;
use catpaw_dom::{Dom, NodeId};

pub(super) fn annotate(
    d: &Dom,
    n: NodeId,
    semantic: &str,
    node: &mut Node,
    focused: Option<NodeId>,
) {
    let el = tag(d, n);
    let attr = |key: &str| d.attr(n, key);
    let has = |key: &str| attr(key).is_some();
    let val = |key: &str| attr(key).unwrap_or("");
    let yes = |key: &str| val(key).eq_ignore_ascii_case("true");
    let set =
        |key: &str| has(key) && !val(key).is_empty() && !val(key).eq_ignore_ascii_case("undefined");
    let r = node.role;
    let attrs = &mut node.attrs;
    attrs.insert("tag".into(), el.to_owned());
    if let Some(id) = attr("id") {
        attrs.insert("id".into(), id.to_owned());
    }
    if !semantic.is_empty() && semantic != "generic" {
        attrs.insert("xml-roles".into(), semantic.to_ascii_lowercase());
    }
    if el == "input" {
        attrs.insert(
            "text-input-type".into(),
            attr("type").unwrap_or("text").to_ascii_lowercase(),
        );
    }
    if let Some(level) = el
        .strip_prefix('h')
        .filter(|v| matches!(*v, "1" | "2" | "3" | "4" | "5" | "6"))
    {
        attrs.insert("level".into(), level.to_owned());
    }
    if has("placeholder") {
        attrs.insert("placeholder-text".into(), val("placeholder").into());
    }
    if has("title") {
        attrs.insert("title".into(), val("title").into());
    }
    for (key, out) in [
        ("aria-braillelabel", "braillelabel"),
        ("aria-brailleroledescription", "brailleroledescription"),
        ("aria-roledescription", "roledescription"),
        ("aria-level", "level"),
        ("aria-keyshortcuts", "keyshortcuts"),
        ("aria-placeholder", "placeholder-text"),
        ("aria-valuetext", "valuetext"),
        ("aria-posinset", "posinset"),
        ("aria-setsize", "setsize"),
        ("aria-colcount", "colcount"),
        ("aria-colindex", "colindex"),
        ("aria-colindextext", "colindextext"),
        ("aria-colspan", "colspan"),
        ("aria-rowcount", "rowcount"),
        ("aria-rowindex", "rowindex"),
        ("aria-rowindextext", "rowindextext"),
        ("aria-rowspan", "rowspan"),
        ("aria-sort", "sort"),
        ("aria-current", "current"),
        ("aria-grabbed", "grabbed"),
        ("aria-dropeffect", "dropeffect"),
        ("aria-autocomplete", "autocomplete"),
        ("aria-invalid", "invalid"),
        ("aria-haspopup", "haspopup"),
        ("aria-live", "live"),
        ("aria-relevant", "relevant"),
        ("aria-atomic", "atomic"),
        ("aria-busy", "busy"),
    ] {
        if set(key) {
            attrs.insert(out.into(), val(key).to_owned());
        }
    }
    if set("aria-label") || set("aria-labelledby") {
        attrs.insert("explicit-name".into(), "true".into());
    }
    if !has("aria-live") {
        match r {
            role::ALERT | role::NOTIFICATION => {
                attrs.insert("live".into(), "assertive".into());
            }
            role::STATUS_BAR | role::LOG => {
                attrs.insert("live".into(), "polite".into());
            }
            _ => {}
        }
    }

    if node.supports_range() || r == role::SEPARATOR && has("tabindex") {
        for key in ["min", "max", "now"] {
            let native = if key == "now" { "value" } else { key };
            if let Some(value) = attr(&format!("aria-value{key}")).or_else(|| attr(native)) {
                node.attrs.insert(format!("value{key}"), value.to_owned());
            }
        }
        if let Some(step) = attr("step") {
            node.attrs.insert("step".into(), step.to_owned());
        }
    }
    if semantic == "searchbox" {
        node.attrs.insert("text-input-type".into(), "search".into());
    }
    if let Some(live) = node.attrs.get("live").cloned() {
        node.attrs.insert("container-live".into(), live);
    }
    let s = &mut node.state;
    if r == role::COMBO_BOX {
        *s |= state::HAS_POPUP | state::EXPANDABLE;
        if !set("aria-expanded") {
            *s |= state::COLLAPSED;
        }
        if !set("aria-haspopup") {
            node.attrs.insert("haspopup".into(), "listbox".into());
        }
    }
    if set("aria-current") && !val("aria-current").eq_ignore_ascii_case("false") {
        *s |= state::ACTIVE;
        if !matches!(
            val("aria-current"),
            "true" | "page" | "step" | "location" | "date" | "time"
        ) {
            node.attrs.insert("current".into(), "true".into());
        }
    }
    if yes("aria-haspopup") {
        node.attrs.insert("haspopup".into(), "menu".into());
    }
    let disabled = has("disabled")
        || yes("aria-disabled")
        || (matches!(el, "button" | "input" | "select" | "textarea" | "fieldset")
            && d.disabled_by_fieldset(n));
    if disabled {
        *s &= !(state::ENABLED | state::SENSITIVE)
    }
    if focused == Some(n) || d.element(n).is_some_and(|v| v.focused) {
        *s |= state::FOCUSED
    }
    if has("tabindex")
        || el == "summary"
        || matches!(el, "a" | "area") && has("href")
        || !disabled && matches!(el, "button" | "input" | "select" | "textarea")
    {
        *s |= state::FOCUSABLE;
    }
    if yes("aria-busy") {
        *s |= state::BUSY
    }
    if yes("aria-modal") {
        *s |= state::MODAL
    }
    if yes("aria-required") || has("required") {
        *s |= state::REQUIRED
    }
    if (set("aria-invalid") && !val("aria-invalid").eq_ignore_ascii_case("false"))
        || (!set("aria-invalid")
            && d.element(n)
                .is_some_and(|e| e.constraint_valid == Some(false)))
    {
        *s |= state::INVALID_ENTRY;
        let invalid = match val("aria-invalid") {
            "grammar" => "grammar",
            "spelling" => "spelling",
            _ => "true",
        };
        node.attrs.insert("invalid".into(), invalid.into());
    }
    if set("aria-haspopup") && !val("aria-haspopup").eq_ignore_ascii_case("false") {
        *s |= state::HAS_POPUP
    }
    if set("aria-expanded") {
        *s |= state::EXPANDABLE
            | if yes("aria-expanded") {
                state::EXPANDED
            } else {
                state::COLLAPSED
            };
    } else if el == "details"
        || el == "summary" && d.parent(n).is_some_and(|p| tag(d, p) == "details")
    {
        let open = has("open")
            || el == "summary" && d.parent(n).is_some_and(|p| d.attr(p, "open").is_some());
        *s |= state::EXPANDABLE
            | if open {
                state::EXPANDED
            } else {
                state::COLLAPSED
            };
    }
    if yes("aria-pressed") {
        *s |= state::PRESSED
    }
    if set("aria-checked")
        || matches!(
            r,
            role::CHECK_BOX | role::RADIO_BUTTON | role::CHECK_MENU_ITEM | role::RADIO_MENU_ITEM
        )
    {
        *s |= state::CHECKABLE;
        if yes("aria-checked")
            || matches!(el, "input" | "option")
                && d.element(n)
                    .and_then(|v| v.checked)
                    .unwrap_or(has("checked"))
        {
            *s |= state::CHECKED
        }
    }
    if d.element(n).is_some_and(|v| v.indeterminate)
        || val("aria-checked") == "mixed"
        || val("aria-pressed") == "mixed"
        || r == role::PROGRESS_BAR && !has("value") && !set("aria-valuenow")
    {
        *s |= state::INDETERMINATE
    }
    if set("aria-selected") || el == "option" || matches!(r, role::PAGE_TAB | role::TREE_ITEM) {
        *s |= state::SELECTABLE;
        if yes("aria-selected")
            || d.element(n)
                .and_then(|v| v.checked)
                .unwrap_or(has("selected"))
        {
            *s |= state::SELECTED
        }
    }
    if yes("aria-multiselectable") || el == "select" && has("multiple") {
        *s |= state::MULTISELECTABLE
    }
    if matches!(val("aria-autocomplete"), "inline" | "list" | "both")
        || el == "input" && has("list")
    {
        *s |= state::SUPPORTS_AUTOCOMPLETION
    }
    let inherited = semantic == "gridcell"
        && !set("aria-readonly")
        && d.ancestors(n)
            .find(|&p| matches!(d.attr(p, "role"), Some("grid" | "treegrid")))
            .is_some_and(|p| d.attr(p, "aria-readonly") == Some("true"));
    let read_only = has("readonly") || yes("aria-readonly") || inherited;
    if read_only {
        *s &= !state::CHECKABLE;
        *s |= state::READ_ONLY
    }
    if matches!(r, role::ENTRY | role::PASSWORD_TEXT) {
        *s |= state::SELECTABLE_TEXT;
        *s |= if el == "textarea" || yes("aria-multiline") {
            state::MULTI_LINE
        } else {
            state::SINGLE_LINE
        };
        if !disabled && !read_only {
            *s |= state::EDITABLE
        }
    }
    if has("contenteditable") && val("contenteditable") != "false" {
        *s |= state::EDITABLE;
    }
    let direction = match val("aria-orientation") {
        "horizontal" => state::HORIZONTAL,
        "vertical" => state::VERTICAL,
        _ => match r {
            role::SLIDER
            | role::SEPARATOR
            | role::TOOL_BAR
            | role::MENU_BAR
            | role::PAGE_TAB_LIST => state::HORIZONTAL,
            role::LIST_BOX | role::SCROLL_BAR | role::TREE | role::MENU => state::VERTICAL,
            _ => 0,
        },
    };
    *s |= direction;
}
