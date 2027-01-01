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

// Cache Storage shares the storage principal, but not the cookie jar.
// Only native, realm-independent fetch snapshots cross the worker boundary.
use catpaw_web::frames::cache_storage;

#[derive(Trace, Finalize, JsData)]
struct CacheHandle(#[unsafe_ignore_trace] cache_storage::Cache);

#[derive(Trace, Finalize, JsData)]
struct PendingPair(#[unsafe_ignore_trace] RefCell<Option<cache_storage::Pair>>);

/// Install native accessors only. Neither the request nor the service
/// worker extension runs until script reads the corresponding property.
pub(super) fn install_storage(ctx: &Context, holder: &JsObject, iface: I) {
    if !runtime(ctx).storage_api.get() {
        return;
    }
    if iface == I::WorkerNavigator {
        let get = NativeFunction::from_copy_closure(|this, _, ctx| {
            this_object(this, I::WorkerNavigator, ctx)?;
            service_api(ctx)?.get(js_string!("container"), ctx)
        });
        holder.insert_property(
            js_string!("serviceWorker"),
            PropertyDescriptor::builder()
                .get(function(ctx, get, "get serviceWorker", 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
        return;
    }
    let get = NativeFunction::from_copy_closure(|this, _, ctx| {
        if !this.is_undefined()
            && !this
                .as_object()
                .is_some_and(|o| JsObject::equals(&o, &ctx.global_object()))
        {
            return Err(illegal_invocation());
        }
        cache_storage::storage(&runtime(ctx).page).map_err(|e| exception_to_js(e, ctx))?;
        cache_api(ctx, "caches")
    });
    holder.insert_property(
        js_string!("caches"),
        PropertyDescriptor::builder()
            .get(function(ctx, get, "get caches", 0, false))
            .enumerable(true)
            .configurable(true)
            .build(),
    );

    let global = ctx.global_object();
    let install = |name: &'static str| {
        let getter = NativeFunction::from_copy_closure(move |_, _, ctx| {
            let value = match name {
                "Cache" | "CacheStorage" => cache_api(ctx, name)?,
                _ => service_api(ctx)?.get(JsString::from(name), ctx)?,
            };
            ctx.global_object()
                .insert_property(JsString::from(name), hidden_descriptor(value.clone()));
            Ok(value)
        });
        let setter = NativeFunction::from_copy_closure(move |this, args, ctx| {
            replace_property(this, name, arg(args, 0), ctx)?;
            Ok(JsValue::undefined())
        });
        lazy_property(
            ctx,
            &global,
            JsString::from(name),
            getter.deferred_global(),
            setter,
        );
    };
    install("Cache");
    install("CacheStorage");
    install("NavigationPreloadManager");
    if iface == I::WorkerGlobalScope {
        for name in [
            "ServiceWorker",
            "ServiceWorkerRegistration",
            "ServiceWorkerContainer",
        ] {
            install(name);
        }
    }
}

fn cache_api(ctx: &mut Context, name: &str) -> JsResult<JsValue> {
    const KEY: &str = "cacheStorageBindings";
    let rt = runtime(ctx);
    if !rt.storage_api.get() {
        return Ok(JsValue::undefined());
    }
    let existing = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object);
    let api = if let Some(api) = existing {
        api
    } else {
        let host = function(
            ctx,
            NativeFunction::from_fn_ptr(cache_op),
            "cacheStorage",
            2,
            false,
        );
        let api = extension_call(ctx, include_str!("extensions/request.js"), &[host.into()])?
            .as_object()
            .ok_or_else(illegal_invocation)?;
        rt.builtins.borrow_mut().insert(KEY, api.clone().into());
        api
    };
    api.get(JsString::from(name), ctx)
}

fn cache_op(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = string_from_js(arg(args, 0), ctx)?;
    let rt = runtime(ctx);
    let store = cache_storage::storage(&rt.page).map_err(|e| exception_to_js(e, ctx))?;
    let first = arg(args, 1);
    match op.as_str() {
        "open" | "has" | "remove" => {
            let name: Vec<u16> = first.to_string(ctx)?.iter().collect();
            return Ok(match op.as_str() {
                "open" => JsObject::from_proto_and_data(None, CacheHandle(store.open(name))).into(),
                "has" => store.has(&name).into(),
                _ => store.delete(&name).into(),
            });
        }
        "names" => {
            return Ok(JsArray::from_iter(
                store
                    .keys()
                    .into_iter()
                    .map(|s| JsValue::from(JsString::from(s.as_slice()))),
                ctx,
            )
            .into());
        }
        "prepare" => {
            let req = object_from_js(first, I::Request, ctx)?;
            let res = object_from_js(arg(args, 2), I::Response, ctx)?;
            let pair = with_cx(ctx, |cx| cache_storage::prepare(cx, req, res))
                .map_err(|e| exception_to_js(e, ctx))?;
            return Ok(
                JsObject::from_proto_and_data(None, PendingPair(RefCell::new(Some(pair)))).into(),
            );
        }
        _ => {}
    }
    let cache = first
        .as_object()
        .and_then(|o| o.downcast_ref::<CacheHandle>().map(|v| v.0.clone()));
    if op == "commit" {
        let cache = cache.ok_or_else(illegal_invocation)?;
        let mut pairs = Vec::new();
        for chunk in args[2..].chunks_exact(2) {
            let pair = chunk[0]
                .as_object()
                .and_then(|o| o.downcast_ref::<PendingPair>().and_then(|v| v.0.take()))
                .ok_or_else(illegal_invocation)?;
            let mut pair = pair;
            if !chunk[1].is_null() {
                pair.set_body(Some(
                    array_buffer_bytes(&chunk[1]).ok_or_else(illegal_invocation)?,
                ));
            }
            pairs.push(pair);
        }
        cache.commit(pairs).map_err(|e| exception_to_js(e, ctx))?;
        return Ok(JsValue::undefined());
    }
    let req = arg(args, 2);
    let id = if req.is_undefined() {
        None
    } else {
        Some(object_from_js(req, I::Request, ctx)?)
    };
    let q = with_cx(ctx, |cx| {
        cache_storage::query(
            cx,
            id,
            arg(args, 3).to_boolean(),
            arg(args, 4).to_boolean(),
            arg(args, 5).to_boolean(),
        )
    })
    .map_err(|e| exception_to_js(e, ctx))?;
    if op == "match" {
        let name = first.as_string().map(|s| s.iter().collect::<Vec<u16>>());
        let found = with_cx(ctx, |cx| match cache {
            Some(cache) => cache.find(cx, &q),
            None => store.find(cx, name.as_deref(), &q),
        });
        return match found {
            Some(id) => rt.wrap_object(id, ctx),
            None => Ok(JsValue::undefined()),
        };
    }
    let cache = cache.ok_or_else(illegal_invocation)?;
    if op == "delete" {
        return Ok(cache.delete(&q).into());
    }
    let ids = with_cx(ctx, |cx| cache.all(cx, &q, op == "keys"));
    let rows = ids
        .into_iter()
        .map(|id| rt.wrap_object(id, ctx))
        .collect::<JsResult<Vec<_>>>()?;
    Ok(JsArray::from_iter(rows, ctx).into())
}
