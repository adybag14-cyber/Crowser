//! Private IndexedDB bindings. Origin and database ownership come from
//! the current runtime. Transfer only structured-clone packets to storage.
use super::*;
use boa_engine::object::builtins::JsWeakMap;
use catpaw_web::indexed_db::{self as database, Acquired, Operation};

pub(super) const NAMES: &[&str] = &[
    "indexedDB",
    "IDBFactory",
    "IDBDatabase",
    "IDBTransaction",
    "IDBRequest",
    "IDBOpenDBRequest",
    "IDBVersionChangeEvent",
    "IDBKeyRange",
    "IDBObjectStore",
    "IDBIndex",
    "IDBRecord",
    "IDBCursor",
    "IDBCursorWithValue",
];

fn encode(ctx: &mut Context, value: &JsValue) -> JsResult<catpaw_js::MessagePacket> {
    let data = value_from_js(value, ctx)?;
    with_cx(ctx, |cx| cx.script.encode_message(&data, vec![]))
        .map(|(packet, _)| packet)
        .map_err(|err| exception_to_js(err, ctx))
}
fn decode(ctx: &mut Context, packet: catpaw_js::MessagePacket) -> JsResult<JsValue> {
    let data = with_cx(ctx, |cx| cx.script.decode_message(packet, &[]))
        .map_err(|err| exception_to_js(err, ctx))?;
    data.into_js(ctx)
}
fn number(args: &[JsValue], i: usize) -> JsResult<u64> {
    arg(args, i)
        .as_number()
        .filter(|n| n.is_finite() && n.fract() == 0. && *n >= 0. && *n <= (1u64 << 53) as f64)
        .map(|n| n as u64)
        .ok_or_else(|| type_error("Invalid database handle or version"))
}

/// Produce the IDB key order as a prefix-free byte string and a detached
/// copy of the key. Type tags sort numbers, dates, strings, binary data
/// and arrays in that order. String units retain UTF-16 ordering.
fn key(
    ctx: &mut Context,
    input: &JsValue,
    bytes: &mut Vec<u8>,
    parents: &mut Vec<JsObject>,
) -> JsResult<JsValue> {
    use boa_engine::object::builtins::JsDate;
    fn invalid(ctx: &mut Context) -> JsError {
        exception_to_js(Exception::dom("DataError", "Invalid database key"), ctx)
    }
    fn numeric(bytes: &mut Vec<u8>, value: f64) {
        let bits = if value == 0. { 0 } else { value.to_bits() };
        let sortable = if value < 0. {
            !bits
        } else {
            bits ^ (1u64 << 63)
        };
        bytes.extend_from_slice(&sortable.to_be_bytes());
    }
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    if parents.len() > 64 || bytes.len() > MAX_BYTES {
        return Err(invalid(ctx));
    }
    if let Some(n) = input.as_number() {
        if n.is_nan() {
            return Err(invalid(ctx));
        }
        bytes.push(1);
        numeric(bytes, n);
        return Ok(if n == 0. { 0.into() } else { n.into() });
    }
    if let Some(text) = input.as_string() {
        if text.len() > MAX_BYTES / 3 {
            return Err(invalid(ctx));
        }
        bytes.push(3);
        for unit in text.iter() {
            bytes.push(1);
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        bytes.push(0);
        return Ok(input.clone());
    }
    let object = input.as_object().ok_or_else(|| invalid(ctx))?;
    if object.is_array() {
        if parents.iter().any(|p| JsObject::equals(p, &object)) {
            return Err(invalid(ctx));
        }
        let len = JsArray::from_object(object.clone())?.length(ctx)?;
        if len > (MAX_BYTES as u64) / 2 {
            return Err(invalid(ctx));
        }
        bytes.push(5);
        parents.push(object.clone());
        let mut list = Vec::new();
        for i in 0..len {
            if !object.has_own_property(i, ctx)? {
                return Err(invalid(ctx));
            }
            let part = object.get(i, ctx)?;
            list.push(key(ctx, &part, bytes, parents)?);
        }
        parents.pop();
        bytes.push(0);
        return Ok(JsArray::from_iter(list, ctx).into());
    }
    if let Ok(date) = JsDate::from_object(object) {
        let ms = date
            .get_time(ctx)?
            .as_number()
            .filter(|n| n.is_finite())
            .ok_or_else(|| invalid(ctx))?;
        bytes.push(2);
        numeric(bytes, ms);
        let copy = JsDate::new(ctx);
        copy.set_time(ms, ctx)?;
        return Ok(copy.into());
    }
    let raw = buffer_from_js(input, ctx).map_err(|_| invalid(ctx))?;
    if raw.len() > MAX_BYTES / 2 {
        return Err(invalid(ctx));
    }
    bytes.push(4);
    for &byte in &raw {
        bytes.extend_from_slice(&[1, byte]);
    }
    bytes.push(0);
    ArrayBufferData(raw).into_js(ctx)
}

fn control(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let page = runtime(ctx).page.clone();
    let op = string_from_js(arg(args, 0), ctx)?;
    match op.as_str() {
        "key" => {
            let mut bytes = Vec::new();
            let normalized = key(ctx, arg(args, 1), &mut bytes, &mut Vec::new())?;
            let units = bytes.into_iter().map(u16::from).collect::<Vec<_>>();
            let token = JsString::from(units.as_slice());
            Ok(JsArray::from_iter([token.into(), normalized], ctx).into())
        }
        "enqueue" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            let ticket =
                database::enqueue_open(&page, &name).map_err(|e| exception_to_js(e, ctx))?;
            Ok((ticket as f64).into())
        }
        "retire" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            database::retire_open(&page, &name, number(args, 2)?);
            Ok(JsValue::undefined())
        }
        "turn" => Ok(JsValue::from(runtime(ctx).indexed_turn.get() as f64)),
        "emit" => {
            let target = object_from_js(arg(args, 1), I::EventTarget, ctx)?;
            let event = object_from_js(arg(args, 2), I::Event, ctx)?;
            let parents = args
                .iter()
                .skip(3)
                .map(|value| object_from_js(value, I::EventTarget, ctx))
                .collect::<JsResult<Vec<_>>>()?;
            if page.try_with::<catpaw_web::events::Event, _>(event, |e| {
                e.dispatching || !e.initialized
            }) != Some(false)
            {
                return Err(illegal_invocation());
            }
            let rt = runtime(ctx);
            let previous = rt.indexed_dispatch.replace(Some(event));
            let (proceed, threw) = with_cx(ctx, |cx| {
                catpaw_web::events::dispatch_database_event(cx, target, event, &parents)
            });
            rt.indexed_dispatch.set(previous);
            Ok(JsValue::from(i32::from(proceed) | (i32::from(threw) << 1)))
        }
        "task" => {
            let cb = callback_from_js(arg(args, 1), CallbackKind::Function, ctx)?;
            catpaw_web::event_loop::queue_request_task(&page, "IndexedDB request", move |cx| {
                if let Err(error) = cx.script.call(&cb, &Value::Undefined, &[]) {
                    cx.report_exception(&error);
                }
            });
            Ok(JsValue::undefined())
        }
        "ready" => {
            let value = arg(args, 1).as_object().ok_or_else(illegal_invocation)?;
            let status = value
                .downcast_ref::<Readiness>()
                .ok_or_else(illegal_invocation)?;
            status.0.set(arg(args, 2).to_boolean());
            Ok(JsValue::undefined())
        }
        "clone" => {
            let value = value_from_js(arg(args, 1), ctx)?;
            let value = with_cx(ctx, |cx| cx.script.clone_for_storage(&value))
                .map_err(|e| exception_to_js(e, ctx))?;
            value.into_js(ctx)
        }
        "list" => {
            let names = database::names(&page).map_err(|e| exception_to_js(e, ctx))?;
            let rows = names
                .into_iter()
                .map(|(name, v)| {
                    Value::Record(vec![
                        ("name".to_string(), Value::String(name)),
                        ("version".to_string(), Value::Number(v as f64)),
                    ])
                })
                .collect();
            Value::Array(rows).into_js(ctx)
        }
        "reserve" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            let connection = number(args, 2)?;
            let write = arg(args, 3).to_boolean();
            let scope = sequence_from_js(arg(args, 4), ctx, string_from_js)?;
            let ticket = database::reserve(&page, &name, connection, write, scope)
                .map_err(|error| exception_to_js(error, ctx))?;
            Ok((ticket as f64).into())
        }
        "open" | "delete" | "read" | "write" => {
            let mode = match op.as_str() {
                "open" => Operation::Open,
                "delete" => Operation::Delete,
                "write" => Operation::Write,
                _ => Operation::Read,
            };
            let name = string_from_js(arg(args, 1), ctx)?;
            let version = number(args, 2)?;
            let connection = number(args, 3)?;
            let notify = arg(args, 4).to_boolean();
            let result = database::acquire(&page, &name, mode, version, connection, notify)
                .map_err(|e| exception_to_js(e, ctx))?;
            let fields = match result {
                Acquired::Busy => vec![js_string!("busy").into()],
                Acquired::Blocked(old) => vec![js_string!("blocked").into(), (old as f64).into()],
                Acquired::Ready {
                    ticket,
                    version,
                    old_version,
                    data,
                } => {
                    let snapshot = if let Some(image) = &data {
                        match decode(ctx, image.schema.clone()) {
                            Ok(data) => data,
                            Err(e) => {
                                let _ = database::finish(&page, &name, ticket, false, None, None);
                                return Err(e);
                            }
                        }
                    } else {
                        JsArray::from_iter([], ctx).into()
                    };
                    let needs_rows = matches!(mode, Operation::Read | Operation::Write)
                        || (mode == Operation::Open && version != old_version);
                    let tokens = if needs_rows && let Some(image) = data {
                        JsArray::from_iter(
                            image
                                .records
                                .iter()
                                .map(|r| JsString::from(r.token.as_str()).into()),
                            ctx,
                        )
                        .into()
                    } else {
                        JsValue::undefined()
                    };
                    vec![
                        js_string!("ready").into(),
                        (ticket as f64).into(),
                        (old_version as f64).into(),
                        (version as f64).into(),
                        snapshot,
                        tokens,
                    ]
                }
            };
            Ok(JsArray::from_iter(fields, ctx).into())
        }
        "record" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            let ticket = number(args, 2)?;
            let index = usize::try_from(number(args, 3)?).map_err(|_| illegal_invocation())?;
            let image = database::snapshot(&page, &name, ticket)
                .map_err(|e| exception_to_js(e, ctx))?
                .ok_or_else(illegal_invocation)?;
            let record = image.records.get(index).ok_or_else(illegal_invocation)?;
            decode(ctx, record.packet.clone())
        }
        "finish" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            let ticket = number(args, 2)?;
            let commit = arg(args, 3).to_boolean();
            let image = if !arg(args, 4).is_undefined() {
                let previous = database::snapshot(&page, &name, ticket)
                    .map_err(|e| exception_to_js(e, ctx))?;
                let schema = encode(ctx, arg(args, 4))?;
                let items =
                    JsArray::from_object(arg(args, 6).as_object().ok_or_else(illegal_invocation)?)?;
                let len = items.length(ctx)?;
                let mut records = Vec::with_capacity((len as usize).min(4096));
                for i in 0..len {
                    let entry = items.get(i, ctx)?;
                    let record = if let Some(index) = entry.as_i32() {
                        previous
                            .as_ref()
                            .and_then(|image| image.records.get(index as usize))
                            .cloned()
                            .ok_or_else(illegal_invocation)?
                    } else {
                        let pair = entry.as_object().ok_or_else(illegal_invocation)?;
                        let token = pair
                            .get(0u32, ctx)?
                            .as_string()
                            .ok_or_else(illegal_invocation)?
                            .to_std_string_lossy();
                        let value = pair.get(1u32, ctx)?;
                        Rc::new(database::Record {
                            token,
                            packet: encode(ctx, &value)?,
                        })
                    };
                    records.push(record);
                }
                Some(database::Image { schema, records })
            } else {
                None
            };
            let client = if arg(args, 5).is_undefined() {
                None
            } else {
                Some(callback_from_js(arg(args, 5), CallbackKind::Function, ctx)?)
            };
            database::finish(&page, &name, ticket, commit, image, client)
                .map_err(|e| exception_to_js(e, ctx))?;
            Ok(JsValue::undefined())
        }
        "close" => {
            let name = string_from_js(arg(args, 1), ctx)?;
            database::close(&page, &name, number(args, 2)?);
            Ok(JsValue::undefined())
        }
        _ => Err(illegal_invocation()),
    }
}

#[derive(Trace, Finalize, JsData)]
struct Readiness(#[unsafe_ignore_trace] Rc<Cell<bool>>);

/// Export a single inert readiness bit. Use the private WeakMap and own
/// data descriptors only. Neither an author's readyState nor a Proxy trap
/// can run while a frame reference is being transferred.
pub(super) fn request_state(
    ctx: &mut Context,
    rt: &Runtime,
    object: &JsObject,
) -> Option<Rc<Cell<bool>>> {
    if object.downcast_ref::<ObjectWrapper>()?.iface != I::EventTarget {
        return None;
    }
    let states = rt.indexed_methods.borrow().as_ref()?.state.clone();
    let data = states.get(object, ctx).ok()?.as_object()?;
    let own = |name: JsString| {
        data.borrow()
            .properties()
            .get(&name.into())?
            .value()
            .cloned()
    };
    let current = own(js_string!("readiness"))?;
    if let Some(value) = current.as_object() {
        return Some(value.downcast_ref::<Readiness>()?.0.clone());
    }
    if !current.is_null() {
        return None;
    }
    let done = own(js_string!("readyState"))?.as_string()? == js_string!("done");
    let flag = Rc::new(Cell::new(done));
    let holder = JsObject::from_proto_and_data(None, Readiness(flag.clone()));
    data.insert_property(
        js_string!("readiness"),
        PropertyDescriptor::builder()
            .value(holder)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
    );
    Some(flag)
}

pub(super) struct Methods {
    state: JsWeakMap,
    functions: Vec<JsObject>,
    accepts: JsObject,
}

/// Only known prototype operations are portable. A script-supplied value
/// (including one installed on the prototype) stays in its original realm.
pub(super) fn method_id(rt: &Runtime, object: &JsObject) -> Option<usize> {
    if !object.is_callable() {
        return None;
    }
    let methods = rt.indexed_methods.borrow();
    let methods = methods.as_ref()?;
    methods
        .functions
        .iter()
        .position(|f| JsObject::equals(f, object))
}

/// Resolve against the receiving realm's private wrapper state. The lease
/// contains only a number and grants no access to an inactive document.
pub(super) fn local_method(
    ctx: &mut Context,
    receiver: &JsValue,
    index: usize,
) -> JsResult<Option<JsObject>> {
    let rt = runtime(ctx);
    let (function, accepts) = {
        let methods = rt.indexed_methods.borrow();
        let Some(methods) = methods.as_ref() else {
            return Ok(None);
        };
        let Some(function) = methods.functions.get(index) else {
            return Ok(None);
        };
        (function.clone(), methods.accepts.clone())
    };
    let matches = accepts.call(
        &JsValue::undefined(),
        &[receiver.clone(), (index as u32).into()],
        ctx,
    )?;
    Ok(matches.to_boolean().then_some(function))
}

pub(super) fn get(ctx: &mut Context, key: &str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    if let Some(api) = rt.indexed_api.borrow().as_ref().cloned() {
        return api.get(JsString::from(key), ctx);
    }
    let parts = string_list_api(ctx)?;
    let names = parts.get(js_string!("get"), ctx)?;
    let host = function(
        ctx,
        NativeFunction::from_fn_ptr(control),
        "database",
        1,
        false,
    );
    let state = JsWeakMap::new(ctx);
    let api = extension_call(
        ctx,
        include_str!("extensions/indexed-db.js"),
        &[host.into(), names, state.clone().into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    let ops = api.get(js_string!("operations"), ctx)?;
    let functions = sequence_from_js(&ops, ctx, |value, _| {
        value.as_callable().ok_or_else(illegal_invocation)
    })?;
    let accepts = api
        .get(js_string!("accepts"), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?;
    rt.indexed_methods.replace(Some(Methods {
        functions,
        accepts,
        state,
    }));
    rt.indexed_api.replace(Some(api.clone()));
    api.get(JsString::from(key), ctx)
}
