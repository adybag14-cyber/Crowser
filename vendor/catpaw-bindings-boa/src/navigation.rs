//! Bind the Navigation API to this document's existing history and event loop.
use super::*;

pub(super) const CACHE: &str = "navigationModule";
pub(super) const NAMES: &[&str] = &[
    "Navigation",
    "NavigationHistoryEntry",
    "NavigationDestination",
    "NavigationTransition",
    "NavigationActivation",
    "NavigateEvent",
    "NavigationCurrentEntryChangeEvent",
    "NavigationPrecommitController",
];

pub(super) fn install_protocol_handlers(ctx: &Context, proto: &JsObject) {
    if !runtime(ctx).page.protocol_handlers_exposed() {
        return;
    }
    for name in ["registerProtocolHandler", "unregisterProtocolHandler"] {
        let method = NativeFunction::from_copy_closure(|this, args, ctx| {
            this_object(this, I::Navigator, ctx)?;
            if args.len() < 2 {
                return Err(type_error("A scheme and a URL are required"));
            }
            let scheme = string_from_js(&args[0], ctx)?;
            let url = string_from_js(&args[1], ctx)?;
            ret(runtime(ctx).page.protocol_handler(&scheme, &url), ctx)
        });
        proto.insert_property(
            JsString::from(name),
            method_descriptor(function(ctx, method, name, 2, false)),
        );
    }
}

pub(super) fn install(ctx: &mut Context) {
    let getter =
        NativeFunction::from_copy_closure(|_, _, ctx| api(ctx)?.get(js_string!("navigation"), ctx));
    let getter = function(ctx, getter, "get navigation", 0, false);
    ctx.global_object().insert_property(
        js_string!("navigation"),
        PropertyDescriptor::builder()
            .get(getter)
            .enumerable(true)
            .configurable(true)
            .build(),
    );
}

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get(CACHE).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let host = function(
        ctx,
        NativeFunction::from_fn_ptr(dispatch),
        "navigation",
        3,
        false,
    );
    let object = extension_call(
        ctx,
        include_str!("extensions/navigation.js"),
        &[host.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    // Location setters on a same-origin WindowProxy belong to its
    // document's realm. Use the saved intrinsic, never a script-supplied
    // window.DOMException constructor.
    let syntax_error = NativeFunction::from_copy_closure(|_, args, ctx| {
        let doc = node_from_js(arg(args, 0), I::Document, ctx)?;
        let message = string_from_js(arg(args, 1), ctx)?;
        ret_document::<()>(Err(Exception::syntax(message)), doc, ctx)
    });
    object.insert_property(
        js_string!("historyLocationSyntaxError"),
        method_descriptor(function(
            ctx,
            syntax_error,
            "historyLocationSyntaxError",
            2,
            false,
        )),
    );
    rt.builtins
        .borrow_mut()
        .insert(CACHE, object.clone().into());
    Ok(object)
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    use catpaw_web::{events, history};
    let op = string_from_js(arg(args, 0), ctx)?;
    let rt = runtime(ctx);
    let page = &rt.page;
    match op.as_str() {
        "snapshot" => {
            let (index, urls) = {
                let history = page.document_history();
                (
                    history.index,
                    history
                        .entries
                        .iter()
                        .map(|e| JsValue::from(JsString::from(e.url.as_str())))
                        .collect::<Vec<_>>(),
                )
            };
            let entries = JsArray::from_iter(urls, ctx);
            let source = page.navigation_source.borrow().clone();
            let (from, kind) = source
                .map_or((JsValue::null(), js_string!("push")), |(url, name)| {
                    (JsString::from(url).into(), JsString::from(name))
                });
            Ok(JsArray::from_iter([index.into(), entries.into(), from, kind.into()], ctx).into())
        }
        "active" => Ok((!page.frames.unloading()).into()),
        "site" => {
            let site = ctx.stack_trace().find_map(|frame| {
                let location = frame.position();
                if !matches!(location.path, boa_engine::vm::SourcePath::Path(_)) {
                    return None;
                }
                let pos = location.position?;
                Some((pos.line_number(), pos.column_number()))
            });
            let (line, column) = site.unwrap_or_default();
            Ok(JsArray::from_iter([JsValue::from(line), JsValue::from(column)], ctx).into())
        }
        "loaded" => Ok(page.frames.completely_loaded().into()),
        "activation" => Ok(page.has_transient_activation().into()),
        "emit" => {
            let target = event_target_from_js(arg(args, 1), ctx)?;
            let id = object_from_js(arg(args, 2), I::Event, ctx)?;
            page.with::<events::Event, _>(id, |event| event.trusted = true)
                .map_err(|e| exception_to_js(e, ctx))?;
            Ok(with_cx(ctx, |cx| events::dispatch(cx, target, id)).into())
        }
        "write" => {
            let url = string_from_js(arg(args, 1), ctx)?;
            let replace = arg(args, 2).to_boolean();
            let result = with_cx(ctx, |cx| history::commit_navigation(cx, url, replace));
            ret(result, ctx)
        }
        "move" => {
            let delta = arg(args, 1).to_i32(ctx)?;
            with_cx(ctx, |cx| history::traverse_entry(cx, delta));
            Ok(JsValue::undefined())
        }
        "scroll" => {
            with_cx(ctx, history::scroll_to_fragment);
            Ok(JsValue::undefined())
        }
        "hash" => {
            let url = string_from_js(arg(args, 1), ctx)?;
            let old = url::Url::parse(&url).map_err(|_| type_error("Invalid navigation origin"))?;
            with_cx(ctx, |cx| history::queue_fragment_event(cx, old));
            Ok(JsValue::undefined())
        }
        _ => Err(illegal_invocation()),
    }
}
