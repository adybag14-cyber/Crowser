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

/// Additional native reflectors share the per-interface installation hook
/// with popover and command attributes. No script is evaluated at startup.
fn install_reflectors(ctx: &Context, proto: &JsObject, iface: I) {
    use catpaw_web::reflect;
    let attributes: &[(&'static str, &'static str)] = match iface {
        I::HTMLElement => &[
            ("draggable", "draggable"),
            ("enterKeyHint", "enterkeyhint"),
            ("inputMode", "inputmode"),
        ],
        I::HTMLAnchorElement | I::HTMLAreaElement => &[("referrerPolicy", "referrerpolicy")],
        I::HTMLTableCellElement => &[("scope", "scope")],
        I::HTMLLinkElement => &[("as", "as")],
        I::HTMLCanvasElement => &[("content", "content")],
        I::Document => &[
            ("fgColor", "text"),
            ("bgColor", "bgcolor"),
            ("linkColor", "link"),
            ("alinkColor", "alink"),
            ("vlinkColor", "vlink"),
        ],
        _ => return,
    };
    for &(key, attr) in attributes {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            if iface == I::Document {
                let value = with_cx(ctx, |cx| match reflect::color_body(cx, node) {
                    Some(body) => reflect::get_string(cx, body, attr),
                    None => Ok(String::new()),
                });
                return ret(value, ctx);
            }
            if attr == "draggable" {
                return with_cx(ctx, |cx| reflect::is_draggable(&cx.dom(), node)).into_js(ctx);
            }
            with_cx(ctx, |cx| reflect::limited_string(cx, node, attr)).into_js(ctx)
        });
        let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let node = this_node(this, iface, ctx)?;
            let input = arg(args, 0);
            with_ce_reactions(ctx, |ctx| {
                let value = if iface == I::Document {
                    string_from_js_null_empty(input, ctx)?
                } else if attr == "draggable" {
                    input.to_boolean().to_string()
                } else {
                    string_from_js(input, ctx)?
                };
                let result = with_cx(ctx, |cx| {
                    let element = if iface == I::Document {
                        let Some(body) = reflect::color_body(cx, node) else {
                            return Ok(());
                        };
                        body
                    } else {
                        node
                    };
                    reflect::set_string(cx, element, attr, value)
                });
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

pub(super) fn install(ctx: &Context, proto: &JsObject, iface: I) {
    if matches!(iface, I::Window | I::WorkerGlobalScope | I::WorkerNavigator) {
        cookie_api::install_storage(ctx, proto, iface);
    }
    if let Some((name, tag)) = match iface {
        I::HTMLDataListElement => Some(("options", "option")),
        I::HTMLMapElement => Some(("areas", "area")),
        _ => None,
    } {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            if let Some(value) = cached(this, name, ctx) {
                return Ok(value);
            }
            let id = with_cx(ctx, |cx| catpaw_web::reflect::descendants(cx, node, tag));
            let value = runtime(ctx).wrap_object(id, ctx)?;
            cache(this, name, &value, ctx);
            Ok(value)
        });
        proto.insert_property(
            JsString::from(name),
            PropertyDescriptor::builder()
                .get(function(ctx, get, &format!("get {name}"), 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if iface == I::HTMLProgressElement {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            Ok(with_cx(ctx, |cx| catpaw_web::reflect::progress_position(cx, node)).into())
        });
        proto.insert_property(
            js_string!("position"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get position", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if matches!(
        iface,
        I::HTMLInputElement
            | I::HTMLButtonElement
            | I::HTMLSelectElement
            | I::HTMLTextAreaElement
            | I::HTMLOutputElement
            | I::HTMLMeterElement
            | I::HTMLProgressElement
    ) {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            if iface == I::HTMLInputElement
                && with_cx(ctx, |cx| {
                    cx.dom()
                        .attr(node, "type")
                        .is_some_and(|v| v.eq_ignore_ascii_case("hidden"))
                })
            {
                return Ok(JsValue::null());
            }
            if let Some(value) = cached(this, "labels", ctx) {
                return Ok(value);
            }
            let list = with_cx(ctx, |cx| catpaw_web::reflect::labels(cx, node));
            let value = runtime(ctx).wrap_object(list, ctx)?;
            cache(this, "labels", &value, ctx);
            Ok(value)
        });
        proto.insert_property(
            js_string!("labels"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get labels", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if iface == I::HTMLElement {
        for (index, name) in ["offsetLeft", "offsetTop", "offsetWidth", "offsetHeight"]
            .into_iter()
            .enumerate()
        {
            let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
                let node = this_node(this, iface, ctx)?;
                catpaw_web::frames::offsets(&runtime(ctx).page, node)[index].into_js(ctx)
            });
            proto.insert_property(
                JsString::from(name),
                PropertyDescriptor::builder()
                    .get(function(ctx, get, &format!("get {name}"), 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
    }
    if iface == I::Document {
        for name in ["elementFromPoint", "elementsFromPoint"] {
            let get = NativeFunction::from_copy_closure(move |this, args, ctx| {
                require_args(args, 2, name)?;
                let doc = this_node(this, iface, ctx)?;
                let x = arg(args, 0).to_number(ctx)?;
                let y = arg(args, 1).to_number(ctx)?;
                if !x.is_finite() || !y.is_finite() {
                    return Err(type_error("Expected finite coordinates"));
                }
                let hits =
                    catpaw_web::frames::document_hits(&runtime(ctx).page, doc, x as f32, y as f32);
                if name == "elementFromPoint" {
                    ret(Ok(hits.into_iter().next()), ctx)
                } else {
                    ret(Ok(hits), ctx)
                }
            });
            proto.insert_property(
                JsString::from(name),
                method_descriptor(function(ctx, get, name, 2, false)),
            );
        }
    }
    if matches!(iface, I::HTMLElement | I::SVGElement) {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let node = this_node(this, iface, ctx)?;
            catpaw_web::csp::nonce(&runtime(ctx).page, node).into_js(ctx)
        });
        let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let node = this_node(this, iface, ctx)?;
            let value = string_from_js(arg(args, 0), ctx)?;
            catpaw_web::csp::set_nonce(&runtime(ctx).page, node, value);
            Ok(JsValue::undefined())
        });
        proto.insert_property(
            js_string!("nonce"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get nonce", 0, false))
                .set(function(ctx, set, "set nonce", 1, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    if iface == I::HTMLFrameElement {
        // Frames share the iframe child navigable and same-origin checks.
        use catpaw_web::{Web, generated::HTMLIFrameElementImpl};
        define_attr(
            ctx,
            proto,
            &AttrDef {
                name: "contentDocument",
                setter: None,
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLFrameElement, ctx)?;
                    let result = with_cx(ctx, |cx| Web::content_document(cx, node));
                    ret(result, ctx)
                },
            },
        );
        define_attr(
            ctx,
            proto,
            &AttrDef {
                name: "contentWindow",
                setter: None,
                getter: |this, _, ctx| {
                    let node = this_node(this, I::HTMLFrameElement, ctx)?;
                    let result = with_cx(ctx, |cx| Web::content_window(cx, node));
                    ret(result, ctx)
                },
            },
        );
        return;
    }
    if iface == I::HTMLImageElement {
        for key in ["currentSrc", "naturalWidth", "naturalHeight", "complete"] {
            let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
                let node = this_node(this, I::HTMLImageElement, ctx)?;
                let (width, height, done, url) =
                    catpaw_web::canvas::image_element_info(&runtime(ctx).page, node);
                match key {
                    "naturalWidth" => width.into_js(ctx),
                    "naturalHeight" => height.into_js(ctx),
                    "complete" => done.into_js(ctx),
                    _ => url.into_js(ctx),
                }
            });
            proto.insert_property(
                JsString::from(key),
                PropertyDescriptor::builder()
                    .get(function(ctx, get, &format!("get {key}"), 0, false))
                    .enumerable(true)
                    .configurable(true)
                    .build(),
            );
        }
        return;
    }
    if iface == I::Navigator {
        return navigation::install_protocol_handlers(ctx, proto);
    }
    install_reflectors(ctx, proto, iface);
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
        I::HTMLInputElement => (
            &["showPicker"],
            &["popoverTargetElement", "popoverTargetAction"],
        ),
        I::HTMLSelectElement => (&["showPicker"], &[]),
        _ => return,
    };
    for &key in methods {
        let native = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let el = this_node(this, iface, ctx)?;
            let arg0 = arg(args, 0);
            match key {
                "showPicker" => ret(runtime(ctx).page.show_picker(el), ctx),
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
                "hidePopover" => {
                    let result = with_cx(ctx, |cx| overlays::hide_popover(cx, el));
                    ret(result, ctx)
                }
                _ => {
                    let (force, invoker) = match (key, arg0.as_object()) {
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
