//! A page's WebAssembly values. Only validated binary modules reach the
//! interpreter. Stores have no filesystem, network or other host imports.
use super::*;
use wasmi::{
    Config, EnforcedLimits, Engine, ExternType, Instance, Linker, Module, Store, StoreLimits,
    StoreLimitsBuilder, Val, ValType,
};

// These payloads contain no Boa values or callbacks. The host functions
// below borrow them only for native work, never while running author code.
#[derive(Trace, Finalize, JsData)]
struct Compiled {
    #[unsafe_ignore_trace]
    module: Module,
    #[unsafe_ignore_trace]
    bytes: Vec<u8>,
}

#[derive(Trace, Finalize, JsData)]
struct Running {
    #[unsafe_ignore_trace]
    store: RefCell<Store<StoreLimits>>,
    #[unsafe_ignore_trace]
    instance: Instance,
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
    let (kind, arity) = signature(ty);
    JsArray::from_iter(
        [
            JsString::from(name).into(),
            JsString::from(kind).into(),
            JsValue::from(arity as u32),
            JsString::from(module.unwrap_or("")).into(),
        ],
        ctx,
    )
    .into()
}

fn evaluate(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(illegal_invocation)?;
    let name = string_from_js(arg(args, 0), ctx)?;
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
    let mut params = Vec::with_capacity(ty.params().len());
    for (i, kind) in ty.params().iter().enumerate() {
        let v = arg(args, i + 1);
        params.push(match kind {
            ValType::I32 => Val::I32(v.to_i32(ctx)?),
            ValType::I64 => Val::I64(v.to_big_int64(ctx)?),
            ValType::F32 => Val::F32((v.to_number(ctx)? as f32).into()),
            ValType::F64 => Val::F64(v.to_number(ctx)?.into()),
            _ => return Err(type_error("Unsupported WebAssembly argument type")),
        });
    }
    let mut results: Vec<_> = ty
        .results()
        .iter()
        .copied()
        .map(Val::default_for_ty)
        .collect();
    {
        let running = object
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        let mut store = running.store.borrow_mut();
        store
            .set_fuel(FUEL)
            .map_err(|e| type_error(&e.to_string()))?;
        func.call(&mut *store, &params, &mut results)
            .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;
    }
    let values = results
        .into_iter()
        .map(|v| {
            Ok(match v {
                Val::I32(n) => JsValue::from(n),
                Val::I64(n) => boa_engine::JsBigInt::from(n).into(),
                Val::F32(n) => JsValue::from(f32::from(n) as f64),
                Val::F64(n) => JsValue::from(f64::from(n)),
                _ => return Err(type_error("Unsupported WebAssembly result type")),
            })
        })
        .collect::<JsResult<Vec<JsValue>>>()?;
    Ok(match values.len() {
        0 => JsValue::undefined(),
        1 => values[0].clone(),
        _ => JsArray::from_iter(values, ctx).into(),
    })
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
        if op == "validate" {
            return Ok(
                (bytes.len() <= MAX_BYTES && Module::validate(&engine(), &bytes).is_ok()).into(),
            );
        }
        if bytes.len() > MAX_BYTES {
            return Ok(JsString::from("Module exceeds the browser byte limit").into());
        }
        let module = match Module::new(&engine(), &bytes) {
            Ok(m) => m,
            Err(e) => return Ok(JsString::from(e.to_string()).into()),
        };
        let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
        return Ok(JsObject::from_proto_and_data(Some(proto), Compiled { module, bytes }).into());
    }
    let obj = input.as_object().ok_or_else(illegal_invocation)?;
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
        "instantiate" => {
            let limits = StoreLimitsBuilder::new()
                .memory_size(32 * 1024 * 1024)
                .table_elements(65536)
                .instances(1)
                .memories(1)
                .tables(8)
                .build();
            let mut store = Store::new(module.engine(), limits);
            store.limiter(|limits| limits);
            store
                .set_fuel(FUEL)
                .map_err(|e| type_error(&e.to_string()))?;
            let linker = Linker::<StoreLimits>::new(module.engine());
            let instance = linker
                .instantiate_and_start(&mut store, module)
                .map_err(|e| type_error(&e.to_string()))?;
            Ok(JsObject::from_proto_and_data(
                None,
                Running {
                    instance,
                    store: RefCell::new(store),
                },
            )
            .into())
        }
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
