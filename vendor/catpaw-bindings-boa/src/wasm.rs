//! A page's WebAssembly values. Only validated binary modules reach the
//! interpreter. Only bindings supplied by the page can be imported.
use super::*;

#[path = "wasm_references.rs"]
mod references;
use wasmi::{
    Config, EnforcedLimits, Engine, ExternType, Instance, Module, ResumableCall, Store,
    StoreLimits, StoreLimitsBuilder, Val, ValType,
};

// Wasmi payloads never contain JS values. Keep callbacks in traced storage
// on the instance, outside the native interpreter.
#[derive(Trace, Finalize, JsData)]
struct Compiled {
    #[unsafe_ignore_trace]
    module: Module,
    #[unsafe_ignore_trace]
    bytes: Vec<u8>,
}

#[derive(Trace, Finalize, JsData)]
struct Running {
    imports: Vec<JsValue>,
    #[unsafe_ignore_trace]
    store: RefCell<Store<Execution>>,
    #[unsafe_ignore_trace]
    instance: Instance,
}

struct Execution {
    limits: StoreLimits,
    callback: Option<(usize, Vec<Val>)>,
}

const MAX_BYTES: usize = 16 * 1024 * 1024;
const FUEL: u64 = 10_000_000;

fn engine() -> Engine {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .enforced_limits(EnforcedLimits::strict());
    Engine::new(&config)
}

fn signature(ty: &ExternType) -> (&'static str, usize) {
    match ty {
        ExternType::Func(f) => ("function", f.params().len()),
        ExternType::Global(_) => ("global", 0),
        ExternType::Memory(_) => ("memory", 0),
        ExternType::Table(_) => ("table", 0),
    }
}

fn record(name: &str, ty: &ExternType, module: Option<&str>, ctx: &mut Context) -> JsValue {
    let (contents, mutable) = match ty {
        ExternType::Global(g) => {
            let name = match g.content() {
                ValType::I32 => "i32",
                ValType::I64 => "i64",
                ValType::F32 => "f32",
                ValType::F64 => "f64",
                _ => "unsupported",
            };
            (name, g.mutability().is_mut())
        }
        _ => ("", false),
    };
    let (kind, arity) = signature(ty);
    JsArray::from_iter(
        [
            JsString::from(name).into(),
            JsString::from(kind).into(),
            JsValue::from(arity as u32),
            JsString::from(module.unwrap_or("")).into(),
            JsString::from(contents).into(),
            mutable.into(),
        ],
        ctx,
    )
    .into()
}

fn into_wasm(v: &JsValue, kind: ValType, ctx: &mut Context) -> JsResult<Val> {
    Ok(match kind {
        ValType::I32 => Val::I32(v.to_i32(ctx)?),
        ValType::I64 => Val::I64(v.to_big_int64(ctx)?),
        ValType::F32 => Val::F32((v.to_number(ctx)? as f32).into()),
        ValType::F64 => Val::F64(v.to_number(ctx)?.into()),
        _ => return Err(type_error("Unsupported WebAssembly argument type")),
    })
}

fn from_wasm(v: Val) -> JsResult<JsValue> {
    Ok(match v {
        Val::I32(n) => JsValue::from(n),
        Val::I64(n) => boa_engine::JsBigInt::from(n).into(),
        Val::F32(n) => JsValue::from(f32::from(n) as f64),
        Val::F64(n) => JsValue::from(f64::from(n)),
        _ => return Err(type_error("Unsupported WebAssembly result type")),
    })
}

fn callback_results(v: &JsValue, types: &[ValType], ctx: &mut Context) -> JsResult<Vec<Val>> {
    match types {
        [] => Ok(Vec::new()),
        [ty] => Ok(vec![into_wasm(v, *ty, ctx)?]),
        many => {
            let values = sequence_from_js(v, ctx, |v, _| Ok(v.clone()))?;
            if values.len() != many.len() {
                return Err(type_error("Wrong result count from WebAssembly import"));
            }
            values
                .iter()
                .zip(many)
                .map(|(val, &ty)| into_wasm(val, ty, ctx))
                .collect()
        }
    }
}

fn runtime_error(ctor: &JsValue, message: &str, ctx: &mut Context) -> JsResult<JsValue> {
    let ctor = ctor.as_object().ok_or_else(illegal_invocation)?;
    let exception = ctor.construct(&[JsString::from(message).into()], None, ctx)?;
    Err(boa_engine::JsError::from_opaque(exception.into()))
}

fn evaluate(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(illegal_invocation)?;
    let name = string_from_js(arg(args, 0), ctx)?;
    let runtime_error_ctor = arg(args, 1);
    let (func, ty) = {
        let running = object
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        let store = running.store.borrow();
        let f = running
            .instance
            .get_func(&*store, &name)
            .ok_or_else(illegal_invocation)?;
        (f, f.ty(&*store))
    };
    let params = ty
        .params()
        .iter()
        .enumerate()
        .map(|(i, &t)| into_wasm(arg(args, i + 2), t, ctx))
        .collect::<JsResult<Vec<_>>>()?;
    let mut results: Vec<_> = ty
        .results()
        .iter()
        .copied()
        .map(Val::default_for_ty)
        .collect();
    let mut continuation: Option<(wasmi::ResumableCallHostTrap, Vec<Val>, u64)> = None;
    loop {
        // The interpreter stores only a numeric import index and unboxed
        // arguments. Drop all store and GC borrows before invoking author
        // code. A callback can synchronously reenter this same instance.
        let (call, request, fuel) = {
            let running = object
                .downcast_ref::<Running>()
                .ok_or_else(illegal_invocation)?;
            let mut store = running.store.borrow_mut();
            let call = if let Some((trap, values, remaining)) = continuation.take() {
                store
                    .set_fuel(remaining)
                    .map_err(|e| type_error(&e.to_string()))?;
                trap.resume(&mut *store, &values, &mut results)
            } else {
                store
                    .set_fuel(FUEL)
                    .map_err(|e| type_error(&e.to_string()))?;
                func.call_resumable(&mut *store, &params, &mut results)
            };
            let pending = store.data_mut().callback.take();
            let request = if let Some((index, inputs)) = pending {
                let target = running
                    .imports
                    .get(index)
                    .cloned()
                    .ok_or_else(illegal_invocation)?;
                let signature = match &call {
                    Ok(ResumableCall::HostTrap(trap)) => trap.host_func().ty(&*store),
                    _ => ty.clone(),
                };
                Some((target, inputs, signature))
            } else {
                None
            };
            let fuel = store.get_fuel().map_err(|e| type_error(&e.to_string()))?;
            (call, request, fuel)
        };
        if let Some((target, params, signature)) = request {
            let params = params
                .into_iter()
                .map(from_wasm)
                .collect::<JsResult<Vec<_>>>()?;
            let target = target.as_object().ok_or_else(illegal_invocation)?;
            let value = target.call(&JsValue::undefined(), &params, ctx)?;
            let values = callback_results(&value, signature.results(), ctx)?;
            if let Ok(ResumableCall::HostTrap(trap)) = call {
                continuation = Some((trap, values, fuel));
                continue;
            }
            // A direct export of a host function has no guest call stack.
            results = values;
            break;
        }
        match call {
            Ok(ResumableCall::Finished) => break,
            Ok(ResumableCall::OutOfFuel(_)) => {
                return runtime_error(
                    runtime_error_ctor,
                    "WebAssembly execution budget exhausted",
                    ctx,
                );
            }
            Ok(ResumableCall::HostTrap(trap)) => {
                return runtime_error(runtime_error_ctor, &trap.host_error().to_string(), ctx);
            }
            Err(e) if e.as_trap_code() == Some(wasmi::TrapCode::StackOverflow) => {
                // Use the realm's ordinary stack-exhaustion error class.
                return Err(JsNativeError::range()
                    .with_message("Maximum call stack size exceeded")
                    .into());
            }
            Err(e) => return runtime_error(runtime_error_ctor, &e.to_string(), ctx),
        }
    }
    let mut values = results
        .into_iter()
        .map(from_wasm)
        .collect::<JsResult<Vec<JsValue>>>()?;
    Ok(match values.len() {
        0 => JsValue::undefined(),
        1 => values.pop().expect("one result"),
        _ => JsArray::from_iter(values, ctx).into(),
    })
}

fn global_access(
    instance: &JsObject,
    name: &str,
    value: Option<&JsValue>,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let (global, kind) = {
        let running = instance
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        let store = running.store.borrow();
        let g = running
            .instance
            .get_global(&*store, name)
            .ok_or_else(illegal_invocation)?;
        (g, g.ty(&*store).content())
    };
    let next = value.map(|v| into_wasm(v, kind, ctx)).transpose()?;
    let running = instance
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    let mut store = running.store.borrow_mut();
    if let Some(val) = next {
        global
            .set(&mut *store, val)
            .map_err(|e| type_error(&e.to_string()))?;
        Ok(JsValue::undefined())
    } else {
        from_wasm(global.get(&*store))
    }
}

fn instantiate(module: &Module, bindings: &JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(32 * 1024 * 1024)
        .table_elements(65536)
        .instances(1)
        .memories(1)
        .tables(8)
        .build();
    let mut store = Store::new(
        module.engine(),
        Execution {
            limits,
            callback: None,
        },
    );
    store.limiter(|state| &mut state.limits);
    store
        .set_fuel(FUEL)
        .map_err(|e| type_error(&e.to_string()))?;
    let mut imports = Vec::new();
    let mut externals = Vec::new();
    let bindings = bindings.as_object().ok_or_else(illegal_invocation)?;
    for (index, import) in module.imports().enumerate() {
        let value = bindings.get(index, ctx)?;
        let external = match import.ty() {
            ExternType::Func(signature) => {
                if !value.is_callable() {
                    return Err(type_error("Expected a callable import"));
                }
                let func = wasmi::Func::new(
                    &mut store,
                    signature.clone(),
                    move |mut caller, inputs, _| {
                        caller.data_mut().callback = Some((index, inputs.to_vec()));
                        Err(wasmi::Error::new("JavaScript callback"))
                    },
                );
                wasmi::Extern::Func(func)
            }
            ExternType::Global(g) if g.mutability().is_const() => {
                let initial = into_wasm(&value, g.content(), ctx)?;
                wasmi::Extern::Global(wasmi::Global::new(&mut store, initial, g.mutability()))
            }
            _ => return Err(type_error("Unsupported WebAssembly import type")),
        };
        externals.push(external);
        imports.push(value);
    }
    let instance =
        Instance::new(&mut store, module, &externals).map_err(|e| type_error(&e.to_string()))?;
    Ok(JsObject::from_proto_and_data(
        None,
        Running {
            instance,
            imports,
            store: RefCell::new(store),
        },
    )
    .into())
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = string_from_js(arg(args, 0), ctx)?;
    let input = arg(args, 1);
    if op == "memory" {
        let length = arg(args, 2).to_index(ctx)?;
        let max = arg(args, 3);
        let maximum = if max.is_undefined() {
            None
        } else {
            Some(max.to_index(ctx)?)
        };
        return boa_engine::builtins::array_buffer::ArrayBuffer::wasm_buffer(
            input,
            length,
            maximum,
            arg(args, 4).to_boolean(),
            arg(args, 5).to_boolean(),
            ctx,
        );
    }
    if op == "compile" || op == "validate" {
        let bytes = buffer_from_js(input, ctx)?;
        if bytes.len() > MAX_BYTES {
            return Ok(if op == "validate" {
                false.into()
            } else {
                JsString::from("Module exceeds the browser byte limit").into()
            });
        }
        let engine = engine();
        if op == "validate" {
            let valid = Module::validate(&engine, &bytes).is_ok()
                || references::adapt(&bytes)
                    .is_some_and(|data| Module::validate(&engine, &data).is_ok());
            return Ok(valid.into());
        }
        let module = match Module::new(&engine, &bytes) {
            Ok(module) => module,
            Err(error) => {
                let Some(module) =
                    references::adapt(&bytes).and_then(|data| Module::new(&engine, &data).ok())
                else {
                    return Ok(JsString::from(error.to_string()).into());
                };
                module
            }
        };
        let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
        return Ok(JsObject::from_proto_and_data(Some(proto), Compiled { module, bytes }).into());
    }
    let obj = input.as_object().ok_or_else(illegal_invocation)?;
    if op == "global" {
        let key = string_from_js(arg(args, 2), ctx)?;
        return global_access(&obj, &key, args.get(3), ctx);
    }
    let compiled = obj
        .downcast_ref::<Compiled>()
        .ok_or_else(illegal_invocation)?;
    let module = &compiled.module;
    match op.as_str() {
        "imports" => {
            let values = module
                .imports()
                .map(|v| record(v.name(), v.ty(), Some(v.module()), ctx))
                .collect::<Vec<_>>();
            Ok(JsArray::from_iter(values, ctx).into())
        }
        "exports" => {
            let values = module
                .exports()
                .map(|v| record(v.name(), v.ty(), None, ctx))
                .collect::<Vec<_>>();
            Ok(JsArray::from_iter(values, ctx).into())
        }
        "sections" => {
            let key = arg(args, 2)
                .as_string()
                .ok_or_else(illegal_invocation)?
                .to_std_string_lossy();
            let sections = module
                .custom_sections()
                .filter(|s| s.name() == key)
                .map(|s| ArrayBufferData(s.data().to_vec()).into_js(ctx))
                .collect::<JsResult<Vec<_>>>()?;
            Ok(JsArray::from_iter(sections, ctx).into())
        }
        "instantiate" => instantiate(module, arg(args, 2), ctx),
        _ => Err(illegal_invocation()),
    }
}

pub(super) fn namespace(ctx: &mut Context) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(api) = rt.builtins.borrow().get("WebAssembly").cloned() {
        return Ok(api);
    }
    let host = function(ctx, NativeFunction::from_fn_ptr(dispatch), "wasm", 3, false);
    let invoke = function(
        ctx,
        NativeFunction::from_fn_ptr(evaluate),
        "invoke",
        1,
        false,
    );
    let api = extension_call(
        ctx,
        include_str!("extensions/wasm.js"),
        &[host.into(), invoke.into()],
    )?;
    let ctor = api
        .as_object()
        .ok_or_else(illegal_invocation)?
        .get(js_string!("Module"), ctx)?;
    rt.builtins.borrow_mut().insert("originalWasmModule", ctor);
    rt.builtins.borrow_mut().insert("WebAssembly", api.clone());
    Ok(api)
}

pub(crate) fn clone_helper(ctx: &mut Context) -> JsValue {
    let op = NativeFunction::from_copy_closure(|_, args, ctx| {
        let input = arg(args, 0);
        let bytes = if arg(args, 1).to_boolean() {
            input.clone()
        } else {
            let obj = input.as_object().ok_or_else(illegal_invocation)?;
            let Some(compiled) = obj.downcast_ref::<Compiled>() else {
                return Err(exception_to_js(
                    Exception::data_clone("Not a WebAssembly module"),
                    ctx,
                ));
            };
            ArrayBufferData(compiled.bytes.clone()).into_js(ctx)?
        };
        if !arg(args, 1).to_boolean() {
            return Ok(bytes);
        }
        namespace(ctx)?;
        let ctor = runtime(ctx)
            .builtins
            .borrow()
            .get("originalWasmModule")
            .and_then(|v| v.as_object())
            .ok_or_else(illegal_invocation)?;
        Ok(ctor.construct(&[bytes], None, ctx)?.into())
    });
    function(ctx, op, "copyWasm", 2, false).into()
}
