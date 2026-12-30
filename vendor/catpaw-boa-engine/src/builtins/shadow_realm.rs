//! Realm-local scripts, wrappers and module imports for ShadowRealm.
//! Primitive values retain their representation. Objects cross the realm
//! boundary only as non-constructable functions that wrap every argument,
//! receiver and return value.
use crate::{
    Context, JsArgs, JsError, JsNativeError, JsObject, JsResult, JsSymbol, JsValue, NativeFunction,
    builtins::{Promise, eval::Eval, promise::PromiseCapability},
    job::NativeAsyncJob,
    js_string,
    module::{ModuleRequest, Referrer},
    object::{ConstructorBuilder, FunctionObjectBuilder, JsPromise},
    property::{Attribute, PropertyDescriptor},
    realm::Realm,
};
use boa_gc::{Finalize, Trace};
use boa_macros::JsData;

#[derive(Debug, Trace, Finalize, JsData)]
struct Shadow {
    inner: Realm,
}

#[derive(Debug, Trace, Finalize, JsData)]
struct ShadowMarker {
    modules: std::collections::HashMap<String, crate::Module>,
    failures: std::collections::HashMap<String, JsError>,
}

impl Realm {
    /// Return a previously loaded module or parse error from this realm.
    #[must_use]
    pub fn shadow_import(&self, key: &str) -> Option<JsResult<crate::Module>> {
        let data = self.host_defined();
        let marker = data.get::<ShadowMarker>()?;
        marker
            .modules
            .get(key)
            .cloned()
            .map(Ok)
            .or_else(|| marker.failures.get(key).cloned().map(Err))
    }

    /// Keep the host's module map on its owning realm. It becomes
    /// collectible with the realm, including cycles through module records.
    pub fn remember_shadow_import(&self, key: String, result: &JsResult<crate::Module>) {
        if let Some(marker) = self.host_defined_mut().get_mut::<ShadowMarker>() {
            match result {
                Ok(module) => {
                    marker.modules.insert(key, module.clone());
                }
                Err(err) => {
                    marker.failures.insert(key, err.clone());
                }
            }
        }
    }

    /// Whether this realm has a separate module map and no document global.
    #[must_use]
    pub fn is_shadow(&self) -> bool {
        self.host_defined().get::<ShadowMarker>().is_some()
    }
}

fn type_error() -> JsError {
    JsNativeError::typ()
        .with_message("Cannot transfer a value between realms")
        .into()
}
// Engine limits must remain uncatchable. Never coerce a foreign exception
// or look up its name, stack or message through a user-defined accessor.
fn copy_error(err: JsError) -> JsError {
    if err.as_engine().is_some() {
        return err;
    }
    type_error()
}

pub(super) fn install(ctx: &mut Context) -> JsResult<()> {
    let mut ctor = ConstructorBuilder::new(ctx, NativeFunction::from_fn_ptr(construct));
    ctor.name("ShadowRealm")
        .length(0)
        .method(
            NativeFunction::from_fn_ptr(evaluate),
            js_string!("evaluate"),
            1,
        )
        .method(
            NativeFunction::from_fn_ptr(import_value),
            js_string!("importValue"),
            2,
        )
        .property(
            JsSymbol::to_string_tag(),
            js_string!("ShadowRealm"),
            Attribute::CONFIGURABLE,
        );
    let pair = ctor.build();
    ctx.register_global_property(
        js_string!("ShadowRealm"),
        pair.constructor(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}

fn construct(target: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let new_target = target
        .as_object()
        .ok_or_else(|| JsNativeError::typ().with_message("Expected new ShadowRealm()"))?;
    let proto = new_target
        .get(js_string!("prototype"), ctx)?
        .as_object()
        .unwrap_or_else(|| ctx.intrinsics().constructors().object().prototype());
    let inner = ctx.create_realm()?;
    inner.host_defined_mut().insert(ShadowMarker {
        modules: Default::default(),
        failures: Default::default(),
    });
    Ok(
        JsObject::from_proto_and_data_with_shared_shape(ctx.root_shape(), proto, Shadow { inner })
            .upcast()
            .into(),
    )
}

fn inner_realm(this: &JsValue) -> JsResult<Realm> {
    this.as_object()
        .and_then(|o| o.downcast_ref::<Shadow>().map(|data| data.inner.clone()))
        .ok_or_else(|| {
            JsNativeError::typ()
                .with_message("Invalid ShadowRealm receiver")
                .into()
        })
}

fn evaluate(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let inner = inner_realm(this)?;
    let text = args.get_or_undefined(0);
    if !text.is_string() {
        return Err(JsNativeError::typ()
            .with_message("Expected JavaScript source text")
            .into());
    }
    ctx.check_runtime_limits()?;
    let old = ctx.enter_realm(inner);
    // Indirect eval provides fresh lexical declarations, the realm's own
    // globals, the normal host compilation policy and the caller's deadline.
    let mut executing = false;
    let result = Eval::eval_with_phase(text, false, None, false, ctx, &mut executing);
    ctx.enter_realm(old);
    let value = result.map_err(|err| {
        if !executing && err.as_native().is_some_and(JsNativeError::is_syntax) {
            JsNativeError::syntax()
                .with_message("Invalid source text in ShadowRealm")
                .into()
        } else {
            copy_error(err)
        }
    })?;
    wrap(&value, ctx)
}

fn wrap(value: &JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let Some(object) = value.as_object() else {
        return Ok(value.clone());
    };
    if !object.is_callable() {
        return Err(type_error());
    }
    // Read length before name, once each. A wrapper must not retain the
    // originating realm's function prototype or copy its own properties.
    let length = if object
        .has_own_property(js_string!("length"), ctx)
        .map_err(copy_error)?
    {
        object
            .get(js_string!("length"), ctx)
            .map_err(copy_error)?
            .as_number()
            .unwrap_or_default()
            .trunc()
            .max(0.)
    } else {
        0.
    };
    let name = object
        .get(js_string!("name"), ctx)
        .map_err(copy_error)?
        .as_string()
        .unwrap_or_default();
    let function = NativeFunction::from_copy_closure_with_captures(
        |receiver, values, target, ctx| {
            ctx.check_runtime_limits()?;
            let inner = target.get_function_realm(ctx).map_err(copy_error)?;
            let caller = ctx.enter_realm(inner);
            let result = (|| {
                let receiver = wrap(receiver, ctx)?;
                let inputs = values
                    .iter()
                    .map(|v| wrap(v, ctx))
                    .collect::<JsResult<Vec<_>>>()?;
                target.call(&receiver, &inputs, ctx)
            })();
            ctx.enter_realm(caller);
            let value = result.map_err(copy_error)?;
            wrap(&value, ctx)
        },
        object,
    );
    let wrapped = FunctionObjectBuilder::new(ctx.realm(), function)
        .name(name)
        .build();
    wrapped.define_property_or_throw(
        js_string!("length"),
        PropertyDescriptor::builder()
            .value(length)
            .configurable(true)
            .writable(false)
            .enumerable(false),
        ctx,
    )?;
    Ok(wrapped.into())
}

fn import_value(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let inner = inner_realm(this)?;
    let specifier = args.get_or_undefined(0).to_string(ctx)?;
    let name = args
        .get_or_undefined(1)
        .as_string()
        .ok_or_else(|| JsNativeError::typ().with_message("Expected an export name"))?;
    let request = ModuleRequest::from_specifier(specifier);
    let referrer = Referrer::Realm(inner.clone());
    let constructor = ctx.intrinsics().constructors().promise().constructor();
    let result = PromiseCapability::new(&constructor, ctx)?;
    let promise = JsPromise::from_object(result.promise().clone())?;
    if let Err(e) = ctx
        .module_loader()
        .prepare_dynamic_import(&referrer, &request)
    {
        let reason = copy_error(e).into_opaque(ctx)?;
        result
            .reject()
            .call(&JsValue::undefined(), &[reason], ctx)?;
        return Ok(promise.into());
    }
    let ready = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, values, name, ctx| {
                let ns = values
                    .get_or_undefined(0)
                    .as_object()
                    .ok_or_else(type_error)?;
                if !ns.has_own_property(name.clone(), ctx).map_err(copy_error)? {
                    return Err(type_error());
                }
                let value = ns.get(name.clone(), ctx).map_err(copy_error)?;
                wrap(&value, ctx)
            },
            name,
        ),
    )
    .build();
    let failed = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_fn_ptr(|_, _, _| Err(type_error())),
    )
    .build();
    let load = PromiseCapability::new(
        &inner.intrinsics().constructors().promise().constructor(),
        ctx,
    )?;
    let loaded = JsPromise::from_object(load.promise().clone())?;
    Promise::perform_promise_then(&loaded, Some(ready), Some(failed), Some(result), ctx);
    let job = NativeAsyncJob::with_realm(
        async move |ctx| {
            crate::vm::opcode::load_dyn_import(referrer, request, load, 0, ctx).await?;
            Ok(JsValue::undefined())
        },
        inner,
    );
    ctx.enqueue_job(job.into());
    Ok(promise.into())
}
