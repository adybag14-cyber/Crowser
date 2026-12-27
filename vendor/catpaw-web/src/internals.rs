//! Per-element form participation exposed through ElementInternals.
use crate::{
    file_api::{self, Entry},
    forms, node,
    page::Cx,
    validation::Validity,
};
use catpaw_dom::NodeId;
use catpaw_js::{Exception, Fallible, Value};

#[derive(Default)]
pub(crate) struct Control {
    pub flags: u32,
    pub message: String,
    pub entries: Vec<(Option<String>, Entry)>,
}

fn check(cx: &Cx<'_>, el: NodeId) -> Fallible<()> {
    node::check(cx, el)?;
    if !cx.dom().element(el).is_some_and(|e| e.form_associated) {
        return Err(Exception::not_supported(
            "This element is not a form control",
        ));
    }
    Ok(())
}

pub fn form(cx: &Cx<'_>, el: NodeId) -> Fallible<Option<NodeId>> {
    check(cx, el)?;
    Ok(forms::form_owner(&cx.dom(), el))
}

pub fn labels(cx: &Cx<'_>, el: NodeId) -> Fallible<catpaw_js::ObjectId> {
    check(cx, el)?;
    Ok(crate::collections::node_list(
        cx.page,
        crate::collections::ListSource::Labels(el),
    ))
}

pub fn set_value(cx: &mut Cx<'_>, el: NodeId, value: Value) -> Fallible<()> {
    check(cx, el)?;
    let entries = match value {
        Value::Null => Vec::new(),
        Value::String(s) => vec![(None, Entry::Text(s))],
        Value::Object(id) => file_api::snapshot_form_value(cx, id)?,
        _ => return Err(Exception::type_error("Invalid form value")),
    };
    let old = std::mem::replace(
        &mut cx
            .page
            .custom_elements
            .controls
            .borrow_mut()
            .entry(el)
            .or_default()
            .entries,
        entries,
    );
    for (_, entry) in old {
        if let Entry::File(file) = entry {
            cx.unpin(file);
        }
    }
    Ok(())
}

pub fn set_validity(
    cx: &mut Cx<'_>,
    el: NodeId,
    flags: u32,
    message: String,
    anchor: Option<NodeId>,
) -> Fallible<()> {
    check(cx, el)?;
    if flags != 0 && message.is_empty() {
        return Err(Exception::type_error(
            "An invalid control needs a validation message",
        ));
    }
    if let Some(node) = anchor
        && !cx.dom().shadow_contains(el, node)
    {
        return Err(Exception::not_found(
            "Validation anchor must be inside the custom element",
        ));
    }
    let mut states = cx.page.custom_elements.controls.borrow_mut();
    let state = states.entry(el).or_default();
    state.flags = flags;
    state.message = if flags == 0 { String::new() } else { message };
    Ok(())
}

pub(crate) fn validity(cx: &Cx<'_>, el: NodeId) -> Validity {
    let dom = cx.dom();
    let candidate = !forms::is_disabled(&dom, el)
        && dom.attr(el, "readonly").is_none()
        && !dom
            .ancestors(el)
            .any(|n| dom.is_html_element(n, "datalist"));
    let states = cx.page.custom_elements.controls.borrow();
    let state = states.get(&el);
    Validity {
        flags: state.map_or(0, |s| s.flags),
        candidate,
        message: state
            .filter(|_| candidate)
            .map(|s| s.message.clone())
            .unwrap_or_default(),
        value: f64::NAN,
        step: None,
        base: 0.,
    }
}
