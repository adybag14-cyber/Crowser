//! Install the custom-element author API on first access in this realm.
use super::*;

pub(super) fn builtin(ctx: &mut Context, key: &'static str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(v) = rt.builtins.borrow().get(key).cloned() {
        return Ok(v);
    }
    let call = NativeFunction::from_copy_closure(|_, args, ctx| {
        let host = node_from_js(arg(args, 0), I::HTMLElement, ctx)?;
        let op = string_from_js(arg(args, 1), ctx)?;
        let value = arg(args, 2);
        use catpaw_web::{custom_elements, internals, validation};
        match op.as_str() {
            "attach" => ret(
                with_cx(ctx, |cx| custom_elements::attach_internals(cx, host)),
                ctx,
            ),
            "shadow" => {
                let root = runtime(ctx)
                    .page
                    .dom
                    .borrow()
                    .element(host)
                    .and_then(|e| e.shadow_root);
                root.into_js(ctx)
            }
            "states" => {
                let states = sequence_from_js(value, ctx, string_from_js)?;
                runtime(ctx)
                    .page
                    .dom
                    .borrow_mut()
                    .set_custom_states(host, states);
                Ok(JsValue::undefined())
            }
            "form" => ret(with_cx(ctx, |cx| internals::form(cx, host)), ctx),
            "labels" => ret(with_cx(ctx, |cx| internals::labels(cx, host)), ctx),
            "value" => {
                let data = if value.is_null_or_undefined() {
                    Value::Null
                } else if let Ok(file) = object_from_js(value, I::File, ctx) {
                    Value::Object(file)
                } else if let Ok(form) = object_from_js(value, I::FormData, ctx) {
                    Value::Object(form)
                } else {
                    Value::String(string_from_js(value, ctx)?)
                };
                ret(with_cx(ctx, |cx| internals::set_value(cx, host, data)), ctx)
            }
            "candidate" | "message" => {
                let state = with_cx(ctx, |cx| validation::state(cx, host))
                    .map_err(|e| exception_to_js(e, ctx))?;
                if op == "candidate" {
                    state.candidate.into_js(ctx)
                } else {
                    state.message.into_js(ctx)
                }
            }
            "validity" => {
                let flags = value.to_u32(ctx)?;
                let message = string_from_js(arg(args, 3), ctx)?;
                let anchor = if arg(args, 4).is_undefined() {
                    None
                } else {
                    Some(node_from_js(arg(args, 4), I::HTMLElement, ctx)?)
                };
                ret(
                    with_cx(ctx, |cx| {
                        internals::set_validity(cx, host, flags, message, anchor)
                    }),
                    ctx,
                )
            }
            "check" => ret(with_cx(ctx, |cx| validation::check(cx, host)), ctx),
            _ => Err(illegal_invocation()),
        }
    });
    let native = function(ctx, call, "elementInternals", 2, false);
    let validity = validation_api(ctx)?.get(js_string!("validity"), ctx)?;
    let api = extension_call(
        ctx,
        include_str!("extensions/internals.js"),
        &[native.into(), validity],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    for name in ["ElementInternals", "CustomStateSet", "attach"] {
        let v = api.get(JsString::from(name), ctx)?;
        rt.builtins.borrow_mut().insert(name, v);
    }
    let value = rt
        .builtins
        .borrow()
        .get(key)
        .cloned()
        .ok_or_else(illegal_invocation)?;
    Ok(value)
}

pub(super) fn attach(this: &JsValue, _args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    this_node(this, I::HTMLElement, ctx)?;
    builtin(ctx, "attach")?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), std::slice::from_ref(this), ctx)
}
