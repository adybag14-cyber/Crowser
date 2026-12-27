//! Runtime additions for the native HTML dialog and popover algorithms.
use super::*;
use catpaw_web::{
    events::{Event, EventData},
    overlays,
};

fn source(value: &JsValue, ctx: &mut Context) -> JsResult<Option<NodeId>> {
    if value.is_null_or_undefined() {
        Ok(None)
    } else {
        node_from_js(value, I::Element, ctx).map(Some)
    }
}

pub(super) fn install(ctx: &Context, proto: &JsObject, iface: I) {
    let (methods, attrs): (&[&'static str], &[&'static str]) = match iface {
        I::HTMLDialogElement => (
            &["show", "showModal", "requestClose", "close"],
            &["returnValue"],
        ),
        I::HTMLElement => (
            &["showPopover", "hidePopover", "togglePopover"],
            &["popover"],
        ),
        I::HTMLButtonElement => (
            &[],
            &[
                "popoverTargetElement",
                "popoverTargetAction",
                "commandForElement",
            ],
        ),
        I::HTMLInputElement => (&[], &["popoverTargetElement", "popoverTargetAction"]),
        _ => return,
    };
    for &key in methods {
        let native = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let el = this_node(this, iface, ctx)?;
            let arg0 = arg(args, 0);
            match key {
                "show" | "showModal" => {
                    let result =
                        with_cx(ctx, |cx| overlays::show(cx, el, key == "showModal", None));
                    ret(result, ctx)
                }
                "requestClose" | "close" => {
                    let value = if arg0.is_undefined() {
                        None
                    } else {
                        Some(string_from_js(arg0, ctx)?)
                    };
                    with_cx(ctx, |cx| {
                        overlays::close(cx, el, value, key == "requestClose", None)
                    });
                    Ok(JsValue::undefined())
                }
                _ => {
                    let (force, invoker) = match (key, arg0.as_object()) {
                        ("hidePopover", _) => (Some(false), None),
                        (_, Some(obj)) => {
                            let force = if key == "showPopover" {
                                Some(true)
                            } else {
                                let force = obj.get(js_string!("force"), ctx)?;
                                (!force.is_undefined()).then(|| force.to_boolean())
                            };
                            let raw = obj.get(js_string!("source"), ctx)?;
                            let invoker = if raw.is_undefined() {
                                None
                            } else {
                                Some(node_from_js(&raw, I::Element, ctx)?)
                            };
                            (force, invoker)
                        }
                        ("showPopover", None) if !arg0.is_null_or_undefined() => {
                            return Err(type_error("Expected an options dictionary"));
                        }
                        ("showPopover", None) => (Some(true), None),
                        _ => (
                            (!arg0.is_null_or_undefined()).then(|| arg0.to_boolean()),
                            None,
                        ),
                    };
                    let result = with_cx(ctx, |cx| overlays::toggle(cx, el, force, invoker));
                    let shown = ret(result, ctx)?;
                    Ok(if key == "togglePopover" {
                        shown
                    } else {
                        JsValue::undefined()
                    })
                }
            }
        });
        proto.insert_property(
            JsString::from(key),
            method_descriptor(function(ctx, native, key, 0, false)),
        );
    }
    for &key in attrs {
        let attr = match key {
            "commandForElement" => "commandfor",
            "popoverTargetElement" => "popovertarget",
            "popoverTargetAction" => "popovertargetaction",
            _ => "popover",
        };
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let el = this_node(this, iface, ctx)?;
            match key {
                "returnValue" => with_cx(ctx, |cx| overlays::return_value(cx, el)).into_js(ctx),
                "popover" => with_cx(ctx, |cx| {
                    overlays::popover(&cx.dom(), el).map(str::to_string)
                })
                .into_js(ctx),
                "popoverTargetAction" => {
                    with_cx(ctx, |cx| overlays::action(&cx.dom(), el).to_owned()).into_js(ctx)
                }
                _ => with_cx(ctx, |cx| overlays::target(cx, el, attr)).into_js(ctx),
            }
        });
        let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let el = this_node(this, iface, ctx)?;
            let value = arg(args, 0);
            with_ce_reactions(ctx, |ctx| {
                let result = match key {
                    "returnValue" => {
                        let v = string_from_js(value, ctx)?;
                        with_cx(ctx, |cx| overlays::set_return_value(cx, el, v));
                        Ok(())
                    }
                    "popover" | "popoverTargetAction" => {
                        let value = if key == "popover" && value.is_null_or_undefined() {
                            None
                        } else {
                            Some(string_from_js(value, ctx)?)
                        };
                        with_cx(ctx, |cx| {
                            catpaw_web::reflect::set_nullable_string(cx, el, attr, value)
                        })
                    }
                    _ => {
                        let target = source(value, ctx)?;
                        with_cx(ctx, |cx| overlays::set_target(cx, el, attr, target))
                    }
                };
                ret(result, ctx)
            })
        });
        proto.insert_property(
            JsString::from(key),
            PropertyDescriptor::builder()
                .get(function(ctx, get, &format!("get {key}"), 0, false))
                .set(function(ctx, set, &format!("set {key}"), 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
}

pub(super) fn event_class(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(value) = rt.builtins.borrow().get(key).cloned() {
        return Ok(value);
    }
    rt.ensure(I::Event, ctx)?;
    let base = rt.constructors.borrow()[I::Event as usize]
        .clone()
        .ok_or_else(illegal_invocation)?;
    let set = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::Event, ctx)?;
        let invoker = source(arg(args, 1), ctx)?;
        let old = string_from_js(arg(args, 2), ctx)?;
        let new = string_from_js(arg(args, 3), ctx)?;
        let command = string_from_js(arg(args, 4), ctx)?;
        let rt = runtime(ctx);
        rt.page
            .with(id, |e: &mut Event| {
                e.data = EventData::ConstructedOverlay {
                    old,
                    new,
                    command,
                    source: invoker,
                };
            })
            .map_err(|e| exception_to_js(e, ctx))?;
        Ok(JsValue::undefined())
    });
    let get = NativeFunction::from_copy_closure(|_, args, ctx| {
        let id = object_from_js(arg(args, 0), I::Event, ctx)?;
        let key = string_from_js(arg(args, 1), ctx)?;
        let rt = runtime(ctx);
        let (data, observer) = rt
            .page
            .with(id, |e: &mut Event| (e.data.clone(), e.current_target))
            .map_err(|e| exception_to_js(e, ctx))?;
        let (source, text) = match data {
            EventData::Toggle { old, new, source } => {
                let open = if key == "oldState" { old } else { new };
                (source, if open { "open" } else { "closed" }.to_owned())
            }
            EventData::Command { source, command } => (Some(source), command),
            EventData::ConstructedOverlay {
                old,
                new,
                command,
                source,
            } => (
                source,
                match key.as_str() {
                    "oldState" => old,
                    "newState" => new,
                    _ => command,
                },
            ),
            _ => return Err(illegal_invocation()),
        };
        if key == "source" {
            let node = if let Some(EventTargetRef::Node(node)) = observer {
                Some(node)
            } else {
                None
            };
            let seen = source.map(|s| rt.page.dom.borrow().retarget(s, node));
            seen.into_js(ctx)
        } else {
            text.into_js(ctx)
        }
    });
    let set = function(ctx, set, "initOverlayEvent", 5, false);
    let get = function(ctx, get, "readOverlayEvent", 2, false);
    let classes = extension_call(
        ctx,
        include_str!("extensions/overlay-events.js"),
        &[base.into(), set.into(), get.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for name in ["ToggleEvent", "CommandEvent"] {
        let value = classes.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().insert(name, value);
    }
    let value = rt
        .builtins
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(value)
}
