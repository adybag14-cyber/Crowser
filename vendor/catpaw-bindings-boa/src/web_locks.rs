//! Web Locks JS bindings. The manager and granted Lock objects are realm-local.
use super::*;
use catpaw_web::web_locks;

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    const KEY: &str = "webLocksApi";
    if let Some(api) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let host = function(
        ctx,
        NativeFunction::from_fn_ptr(dispatch),
        "webLocks",
        6,
        false,
    );
    let api = extension_call(ctx, include_str!("extensions/web-locks.js"), &[host.into()])?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let page = runtime(ctx).page.clone();
    let op = string_from_js(arg(args, 0), ctx)?;
    if op == "query" {
        let rows = web_locks::query(&page).map_err(|e| exception_to_js(e, ctx))?;
        let mut result = Vec::with_capacity(rows.len());
        for row in rows {
            let record = JsArray::from_iter(
                [
                    JsValue::from(JsString::from(row.name)),
                    JsValue::from(row.shared),
                    JsValue::from(row.held),
                    JsValue::from(JsString::from(row.client)),
                ],
                ctx,
            );
            result.push(JsValue::from(record));
        }
        return Ok(JsArray::from_iter(result, ctx).into());
    }
    let name = string_from_js(arg(args, 1), ctx)?;
    match op.as_str() {
        "request" => {
            let shared = arg(args, 2).to_boolean();
            let available = arg(args, 3).to_boolean();
            let steal = arg(args, 4).to_boolean();
            let callback = callback_from_js(arg(args, 5), CallbackKind::Function, ctx)?;
            let id = web_locks::request(&page, name, shared, available, steal, callback)
                .map_err(|e| exception_to_js(e, ctx))?;
            Ok(JsValue::from(id))
        }
        "release" => {
            let id = arg(args, 2).to_index(ctx)?;
            web_locks::release(&page, &name, id);
            Ok(JsValue::undefined())
        }
        "refresh" => {
            web_locks::refresh(&page, &name);
            Ok(JsValue::undefined())
        }
        _ => Err(illegal_invocation()),
    }
}
