//! Cookie Store API bindings, exposed only on supported secure documents.
use super::*;
use catpaw_web::cookie_store;
const CACHE: &str = "cookieStoreInternals";

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(object) = rt.builtins.borrow().get(CACHE).and_then(JsValue::as_object) {
        return Ok(object);
    }
    let host = function(
        ctx,
        NativeFunction::from_fn_ptr(dispatch),
        "cookieStore",
        7,
        false,
    );
    let api = extension_call(
        ctx,
        include_str!("extensions/cookie-store.js"),
        &[host.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    rt.builtins.borrow_mut().insert(CACHE, api.clone().into());
    Ok(api)
}

pub(crate) fn changed(ctx: &mut Context) {
    let rt = runtime(ctx);
    let api = rt.builtins.borrow().get(CACHE).and_then(JsValue::as_object);
    if let Some(api) = api
        && let Ok(value) = api.get(js_string!("observe"), ctx)
        && let Some(fun) = value.as_callable()
    {
        let _ = fun.call(&JsValue::undefined(), &[], ctx);
    }
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    let op = string_from_js(arg(args, 0), ctx)?;
    match op.as_str() {
        "list" => {
            let url = arg(args, 1).as_string().map(|s| s.to_std_string_lossy());
            let values = cookie_store::entries(&rt.page, url.as_deref())
                .map_err(|e| exception_to_js(e, ctx))?;
            let mut rows = Vec::with_capacity(values.len());
            for (key, value) in values {
                let item = JsArray::from_iter(
                    [
                        JsValue::from(JsString::from(key)),
                        JsValue::from(JsString::from(value)),
                    ],
                    ctx,
                );
                rows.push(JsValue::from(item));
            }
            Ok(JsArray::from_iter(rows, ctx).into())
        }
        "write" => {
            let change = cookie_store::Change {
                name: string_from_js(arg(args, 1), ctx)?,
                value: string_from_js(arg(args, 2), ctx)?,
                domain: arg(args, 3).as_string().map(|s| s.to_std_string_lossy()),
                path: string_from_js(arg(args, 4), ctx)?,
                same_site: string_from_js(arg(args, 5), ctx)?,
                max_age: arg(args, 6).as_number().map(|v| v as i64),
            };
            let result = cookie_store::set(&rt.page, change);
            ret(result, ctx)
        }
        "emit" => {
            let target = event_target_from_js(arg(args, 1), ctx)?;
            let event = object_from_js(arg(args, 2), I::Event, ctx)?;
            rt.page
                .with::<catpaw_web::events::Event, _>(event, |e| e.trusted = true)
                .map_err(|e| exception_to_js(e, ctx))?;
            Ok(with_cx(ctx, |cx| catpaw_web::events::dispatch(cx, target, event)).into())
        }
        _ => Err(illegal_invocation()),
    }
}
