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
    memory: Option<MemoryView>,
    imports: Vec<Option<CallTarget>>,
    #[unsafe_ignore_trace]
    store: RefCell<Store<Execution>>,
    #[unsafe_ignore_trace]
    instance: Instance,
}

#[derive(Clone, Trace, Finalize)]
enum CallTarget {
    JavaScript(JsObject),
    WebAssembly(JsObject, String),
}

fn guest_function(object: &JsObject, name: &str) -> JsResult<(wasmi::Func, wasmi::FuncType)> {
    let running = object
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    let store = running.store.borrow();
    let func = running
        .instance
        .get_func(&*store, name)
        .ok_or_else(illegal_invocation)?;
    Ok((func, func.ty(&*store)))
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

/// A dense collection of short exports can have a small fixed compilation
/// cost even when the average function body is only a handful of bytes.
/// Bound both the encoded input and the expanded counts (notably locals)
/// before allowing this separate resource class. Validation is still done
/// by Wasmi on the original binary, with fuel and store limits unchanged.
fn small_module(bytes: &[u8]) -> Option<()> {
    use wasmparser::{Encoding, Parser, Payload, TypeRef};
    if bytes.len() > 32 * 1024 {
        return None;
    }
    let mut funcs = 0u32;
    let mut globals = 0u32;
    let mut memories = 0u32;
    let mut tables = 0u32;
    let mut types = 0u32;
    let mut code = 0u32;
    let mut local_slots = 0u32;
    let mut sig_slots = 0usize;
    for item in Parser::new(0).parse_all(bytes) {
        match item.ok()? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            }
            | Payload::End(_)
            | Payload::CustomSection(_)
            | Payload::StartSection { .. } => {}
            Payload::TypeSection(s) => {
                types = types.checked_add(s.count())?;
                if types > 512 {
                    return None;
                }
                for ty in s.into_iter_err_on_gc_types() {
                    let ty = ty.ok()?;
                    let (a, b) = (ty.params().len(), ty.results().len());
                    if a > 32 || b > 32 {
                        return None;
                    }
                    sig_slots += a + b;
                    if sig_slots > 4096 {
                        return None;
                    }
                }
            }
            Payload::ImportSection(s) if s.count() <= 128 => {
                for entry in s {
                    match entry.ok()?.ty {
                        TypeRef::Func(_) => funcs += 1,
                        TypeRef::Table(_) => tables += 1,
                        TypeRef::Memory(_) => memories += 1,
                        TypeRef::Global(_) => globals += 1,
                        _ => return None,
                    }
                }
            }
            Payload::FunctionSection(s) => funcs = funcs.checked_add(s.count())?,
            Payload::TableSection(s) => tables = tables.checked_add(s.count())?,
            Payload::GlobalSection(s) => globals = globals.checked_add(s.count())?,
            Payload::MemorySection(s) => memories = memories.checked_add(s.count())?,
            Payload::ExportSection(s) if s.count() <= 1024 => {}
            Payload::ElementSection(s) if s.count() <= 128 => {}
            Payload::DataSection(s) if s.count() <= 256 => {}
            Payload::DataCountSection { count, .. } if count <= 256 => {}
            Payload::CodeSectionStart { count, size, .. } if count <= 512 && size <= 24 * 1024 => {
                code = count
            }
            Payload::CodeSectionEntry(body) => {
                code = code.checked_sub(1)?;
                let mut locals = 0u32;
                for group in body.get_locals_reader().ok()? {
                    locals = locals.checked_add(group.ok()?.0)?;
                    if locals > 1024 {
                        return None;
                    }
                }
                local_slots = local_slots.checked_add(locals)?;
                if local_slots > 8192 {
                    return None;
                }
            }
            _ => return None,
        }
        if funcs > 512 || globals > 256 || memories > 1 || tables > 8 {
            return None;
        }
    }
    (code == 0 && funcs > 0).then_some(())
}

fn checked_module<T>(
    engine: &Engine,
    bytes: &[u8],
    process: impl Fn(&Engine, &[u8]) -> Result<T, wasmi::Error>,
) -> Result<T, wasmi::Error> {
    use wasmi::errors::{EnforcedLimitsError, ErrorKind};
    match process(engine, bytes) {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::UserLimits(EnforcedLimitsError::MinAvgBytesPerFunction { .. })
            ) && small_module(bytes).is_some() =>
        {
            let mut config = Config::default();
            config.consume_fuel(true);
            process(&Engine::new(&config), bytes)
        }
        outcome => outcome,
    }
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
    let (minimum, maximum, wide) = if let ExternType::Memory(memory) = ty {
        (memory.minimum(), memory.maximum(), memory.is_64())
    } else {
        (0, None, false)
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
            minimum.into(),
            maximum.map_or_else(JsValue::undefined, JsValue::from),
            wide.into(),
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

fn runtime_error<T>(ctor: &JsValue, message: &str, ctx: &mut Context) -> JsResult<T> {
    let ctor = ctor.as_object().ok_or_else(illegal_invocation)?;
    let exception = ctor.construct(&[JsString::from(message).into()], None, ctx)?;
    Err(boa_engine::JsError::from_opaque(exception.into()))
}

fn evaluate(this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let object = this.as_object().ok_or_else(illegal_invocation)?;
    let name = string_from_js(arg(args, 0), ctx)?;
    let runtime_error_ctor = arg(args, 1);
    let (func, ty) = guest_function(&object, &name)?;
    let params = ty
        .params()
        .iter()
        .enumerate()
        .map(|(i, &t)| into_wasm(arg(args, i + 2), t, ctx))
        .collect::<JsResult<Vec<_>>>()?;
    let results = execute(&object, func, &ty, &params, runtime_error_ctor, 0, ctx)?;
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

fn execute(
    object: &JsObject,
    func: wasmi::Func,
    ty: &wasmi::FuncType,
    params: &[Val],
    runtime_error_ctor: &JsValue,
    depth: u16,
    ctx: &mut Context,
) -> JsResult<Vec<Val>> {
    if depth >= 64 {
        return Err(JsNativeError::range()
            .with_message("Maximum WebAssembly link depth exceeded")
            .into());
    }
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
        synchronize(object, true, ctx)?;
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
                func.call_resumable(&mut *store, params, &mut results)
            };
            let pending = store.data_mut().callback.take();
            let request = if let Some((index, inputs)) = pending {
                let target = running
                    .imports
                    .get(index)
                    .and_then(Clone::clone)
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
        synchronize(object, false, ctx)?;
        if let Some((target, params, signature)) = request {
            let values = match &target {
                CallTarget::JavaScript(target) => {
                    let params = params
                        .into_iter()
                        .map(from_wasm)
                        .collect::<JsResult<Vec<_>>>()?;
                    let value = target.call(&JsValue::undefined(), &params, ctx)?;
                    callback_results(&value, signature.results(), ctx)?
                }
                CallTarget::WebAssembly(callee, name) => {
                    // Do not round an f32 through a JS number, canonicalize
                    // NaNs, or try to represent a vector as a JS value.
                    let (func, ty) = guest_function(callee, name)?;
                    execute(
                        callee,
                        func,
                        &ty,
                        &params,
                        runtime_error_ctor,
                        depth + 1,
                        ctx,
                    )?
                }
            };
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
    Ok(results)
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

/// Shared between the page's memory object and a single Wasmi instance.
/// No raw Wasmi memory pointer can outlive the store borrow. JS can grow
/// or replace its exposed buffer during a callback.
#[derive(Trace, Finalize)]
struct MemoryView {
    #[unsafe_ignore_trace]
    memory: wasmi::Memory,
    state: JsObject,
}

fn state_buffer(state: &JsObject, ctx: &mut Context) -> JsResult<JsArrayBuffer> {
    let buffer = state
        .get(js_string!("buffer"), ctx)?
        .as_object()
        .ok_or_else(illegal_invocation)?;
    JsArrayBuffer::from_object(buffer)
}

fn import_memory(
    state: &JsObject,
    store: &mut Store<Execution>,
    wide: bool,
    ctx: &mut Context,
) -> JsResult<wasmi::Memory> {
    let data = state_buffer(state, ctx)?;
    let length = (data.byte_length() / 65536) as u64;
    let max = state
        .get(js_string!("maximum"), ctx)?
        .as_number()
        .map(|n| n as u64);
    let mut builder = wasmi::MemoryType::builder();
    builder.memory64(wide).min(length).max(max);
    let ty = builder.build().map_err(|e| type_error(&e.to_string()))?;
    let memory = wasmi::Memory::new(&mut *store, ty).map_err(|e| type_error(&e.to_string()))?;
    let bytes = data.data().ok_or_else(illegal_invocation)?;
    memory.data_mut(store).copy_from_slice(&bytes);
    Ok(memory)
}

/// Transfer bytes at language boundaries including traps and pauses for host
/// functions. A module with no externally visible memory incurs no copies.
fn synchronize(obj: &JsObject, to_guest: bool, ctx: &mut Context) -> JsResult<()> {
    let (memory, state, size) = {
        let running = obj
            .downcast_ref::<Running>()
            .ok_or_else(illegal_invocation)?;
        let Some(view) = &running.memory else {
            return Ok(());
        };
        let store = running.store.borrow();
        (
            view.memory,
            view.state.clone(),
            view.memory.data_size(&*store),
        )
    };
    let mut buffer = state_buffer(&state, ctx)?;
    if !to_guest && size > buffer.byte_length() {
        let max = state
            .get(js_string!("maximum"), ctx)?
            .as_number()
            .map(|n| n as u64 * 65536);
        let resizable = state.get(js_string!("resizable"), ctx)?.to_boolean();
        let new = boa_engine::builtins::array_buffer::ArrayBuffer::wasm_buffer(
            &buffer.into(),
            size as u64,
            max,
            false,
            resizable,
            ctx,
        )?;
        state.set(js_string!("buffer"), new.clone(), true, ctx)?;
        buffer = JsArrayBuffer::from_object(new.as_object().ok_or_else(illegal_invocation)?)?;
    }
    let running = obj
        .downcast_ref::<Running>()
        .ok_or_else(illegal_invocation)?;
    let mut store = running.store.borrow_mut();
    if to_guest {
        let bytes = buffer.data().ok_or_else(illegal_invocation)?;
        if bytes.len() > size {
            let delta = (bytes.len() - size) / 65536;
            memory
                .grow(&mut *store, delta as u64)
                .map_err(|e| type_error(&e.to_string()))?;
        }
        let target = memory.data_mut(&mut *store);
        if target.len() != bytes.len() {
            return Err(type_error("Mismatched WebAssembly memory size"));
        }
        target.copy_from_slice(&bytes);
    } else {
        let mut bytes = buffer.data_mut().ok_or_else(illegal_invocation)?;
        let src = memory.data(&*store);
        if bytes.len() != src.len() {
            return Err(type_error("Mismatched WebAssembly buffer size"));
        }
        bytes.copy_from_slice(src);
    }
    Ok(())
}

fn instantiate(
    module: &Module,
    bindings: &JsValue,
    memory_state: &JsValue,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(boa_engine::builtins::array_buffer::ArrayBuffer::WASM_LIMIT as usize)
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
    let mut exposed_memory = None;
    let bindings = bindings.as_object().ok_or_else(illegal_invocation)?;
    for (index, import) in module.imports().enumerate() {
        let value = bindings.get(index, ctx)?;
        let mut call_target = None;
        let external = match import.ty() {
            ExternType::Func(signature) => {
                let target = value.as_object().ok_or_else(illegal_invocation)?;
                call_target = Some(if target.is_callable() {
                    CallTarget::JavaScript(target)
                } else {
                    let callee = target
                        .get(js_string!("instance"), ctx)?
                        .as_object()
                        .ok_or_else(illegal_invocation)?;
                    let name = target
                        .get(js_string!("name"), ctx)?
                        .as_string()
                        .ok_or_else(illegal_invocation)?
                        .to_std_string_lossy();
                    let (_, actual) = guest_function(&callee, &name)?;
                    if actual != *signature
                        || actual
                            .params()
                            .iter()
                            .chain(actual.results())
                            .any(|ty| matches!(ty, ValType::FuncRef | ValType::ExternRef))
                    {
                        return Err(type_error("Incompatible WebAssembly function signature"));
                    }
                    CallTarget::WebAssembly(callee, name)
                });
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
            ExternType::Memory(ty) => {
                let state = value.as_object().ok_or_else(illegal_invocation)?;
                let memory = import_memory(&state, &mut store, ty.is_64(), ctx)?;
                exposed_memory = Some(memory);
                wasmi::Extern::Memory(memory)
            }
            ExternType::Global(g) if g.mutability().is_const() => {
                let initial = into_wasm(&value, g.content(), ctx)?;
                wasmi::Extern::Global(wasmi::Global::new(&mut store, initial, g.mutability()))
            }
            _ => return Err(type_error("Unsupported WebAssembly import type")),
        };
        externals.push(external);
        imports.push(call_target);
    }
    let instance = Instance::new(&mut store, module, &externals).map_err(|e| {
        if e.as_trap_code().is_some() {
            JsNativeError::range().with_message(e.to_string()).into()
        } else {
            type_error(&e.to_string())
        }
    })?;
    let memory = if let Some(state) = memory_state.as_object() {
        let memory = exposed_memory
            .or_else(|| {
                module
                    .exports()
                    .find_map(|export| instance.get_memory(&store, export.name()))
            })
            .ok_or_else(illegal_invocation)?;
        Some(MemoryView { memory, state })
    } else {
        None
    };
    let obj = JsObject::from_proto_and_data(
        None,
        Running {
            instance,
            imports,
            store: RefCell::new(store),
            memory,
        },
    );
    // Active data segments and the module's start routine can both write.
    synchronize(&obj, false, ctx)?;
    Ok(obj.into())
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
            let valid = |data: &[u8]| checked_module(&engine, data, Module::validate).is_ok();
            let valid = valid(&bytes) || references::adapt(&bytes).is_some_and(|data| valid(&data));
            return Ok(valid.into());
        }
        let compile = |data: &[u8]| checked_module(&engine, data, |e, b| Module::new(e, b));
        let module = match compile(&bytes) {
            Ok(module) => module,
            Err(error) => {
                let Some(module) = references::adapt(&bytes).and_then(|data| compile(&data).ok())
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
        "instantiate" => instantiate(module, arg(args, 2), arg(args, 3), ctx),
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
