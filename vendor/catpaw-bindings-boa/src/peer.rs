//! Access to author globals in an active same-origin browsing context.
//! Revalidate the two principals for every operation. No JS object or
//! exception from a peer is installed directly in the calling realm.
use super::*;
use catpaw_js::MessagePacket;

fn endpoint(ctx: &mut Context, id: ObjectId) -> Option<(u64, Rc<RefCell<Context>>)> {
    let rt = runtime(ctx);
    let frame = catpaw_web::frames::frame_of_window(&rt.page, WindowRef::Remote(id))?;
    let tree = rt.page.frames.tree();
    let result = tree.try_borrow().ok()?.same_origin_realm(&rt.page, frame);
    result
}

fn encode(ctx: &mut Context, value: &JsValue) -> JsResult<MessagePacket> {
    let value = value_from_js(value, ctx)?;
    with_cx(ctx, |cx| cx.script.encode_message(&value, Vec::new()))
        .map(|(data, _)| data)
        .map_err(|e| exception_to_js(e, ctx))
}

fn decode(ctx: &mut Context, data: MessagePacket) -> JsResult<JsValue> {
    let value = with_cx(ctx, |cx| cx.script.decode_message(data, &[]))
        .map_err(|e| exception_to_js(e, ctx))?;
    value.into_js(ctx)
}

fn gone() -> JsError {
    type_error("The frame is no longer accessible")
}
fn busy() -> JsError {
    type_error("The frame is already running script")
}
fn failed(_: JsError) -> JsError {
    type_error("The operation failed in the other window")
}

fn call(
    ctx: &mut Context,
    id: ObjectId,
    epoch: u64,
    key: &JsString,
    args: &[JsValue],
) -> JsResult<JsValue> {
    let arguments = JsArray::from_iter(args.iter().cloned(), ctx);
    let data = encode(ctx, &arguments.into())?;
    let (current, cell) = endpoint(ctx, id).ok_or_else(gone)?;
    if epoch != current {
        return Err(gone());
    }
    let result = {
        let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
        let global = peer.global_object();
        if !global
            .has_own_property(key.clone(), &mut peer)
            .map_err(failed)?
        {
            return Err(gone());
        }
        let function = global
            .get(key.clone(), &mut peer)
            .map_err(failed)?
            .as_callable()
            .ok_or_else(gone)?;
        let array = decode(&mut peer, data)
            .map_err(failed)?
            .as_object()
            .ok_or_else(gone)?;
        let mut remote = Vec::with_capacity(args.len());
        for i in 0..args.len() {
            remote.push(array.get(i, &mut peer).map_err(failed)?);
        }
        let value = function
            .call(&global.into(), &remote, &mut peer)
            .map_err(failed)?;
        encode(&mut peer, &value).map_err(failed)?
    };
    decode(ctx, result)
}

pub(super) fn read(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let key = arg(args, 1);
    if key
        .as_symbol()
        .is_some_and(|s| s == runtime(ctx).target_symbol)
    {
        return Ok(target.into());
    }
    let name = property_key(key, ctx)?;
    // Document and location access, language intrinsics and messaging
    // use the browser's own WindowProxy implementation.
    if target.has_property(name.clone(), ctx)? || !key.is_string() {
        return target.get(name, ctx);
    }
    let id = target
        .downcast_ref::<ObjectWrapper>()
        .ok_or_else(illegal_invocation)?
        .id;
    if let Some(key) = key.as_string() {
        let name = key.to_std_string_lossy();
        if let Some(child) = with_cx(ctx, |cx| catpaw_web::frames::indexed_window(cx, id, &name)) {
            return child.into_js(ctx);
        }
    }
    let Some((epoch, cell)) = endpoint(ctx, id) else {
        return Ok(JsValue::undefined());
    };
    let Some(key) = key.as_string() else {
        return Ok(JsValue::undefined());
    };
    let packet = {
        let Ok(mut peer) = cell.try_borrow_mut() else {
            return Ok(JsValue::undefined());
        };
        let global = peer.global_object();
        if !global
            .has_own_property(key.clone(), &mut peer)
            .map_err(failed)?
        {
            return Ok(JsValue::undefined());
        }
        let result = global.get(key.clone(), &mut peer).map_err(failed)?;
        if let Some(object) = result.as_object()
            && let Some(binding) = imported(&mut peer, &object)
            && let Some(original) = runtime(ctx).peers.original(&binding)
        {
            return Ok(original.into());
        }
        if result.is_callable() {
            let invoke = NativeFunction::from_copy_closure_with_captures(
                move |_, args, key, ctx| call(ctx, id, epoch, key, args),
                key,
            );
            return Ok(function(ctx, invoke, "windowFunction", 0, false).into());
        }
        encode(&mut peer, &result).map_err(failed)?
    };
    decode(ctx, packet)
}

pub(super) fn write(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let key = property_key(arg(args, 1), ctx)?;
    let value = arg(args, 2);
    if target.has_property(key.clone(), ctx)? || !arg(args, 1).is_string() {
        return Ok(target.set(key, value.clone(), false, ctx)?.into());
    }
    let id = target
        .downcast_ref::<ObjectWrapper>()
        .ok_or_else(illegal_invocation)?
        .id;
    let Some((epoch, cell)) = endpoint(ctx, id) else {
        return Ok(false.into());
    };
    let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
    let copy = transfer_property(ctx, &mut peer, value)?;
    // Serializing a value can run arbitrary getters, including ones
    // that remove or navigate the frame.
    let (current, _) = endpoint(ctx, id).ok_or_else(gone)?;
    if current != epoch {
        return Err(gone());
    }
    let global = peer.global_object();
    Ok(global
        .set(key, copy, false, &mut peer)
        .map_err(failed)?
        .into())
}

// Each source realm owns its JS handles. Receivers keep only a lease
// identifying a value and the originating browsing context. A navigation
// replaces the registry and invalidates old leases, even at the same URL.
#[derive(Default)]
pub(super) struct Registry {
    exports: RefCell<Vec<(std::rc::Weak<Lease>, JsObject)>>,
    imports: RefCell<Vec<(std::rc::Weak<Lease>, JsObject)>>,
}

struct Lease {
    frame: catpaw_web::frames::FrameId,
    epoch: u64,
}

#[derive(Clone, Trace, Finalize, JsData)]
struct Bound {
    // Contains only the frame number and generation, with no GC values.
    #[unsafe_ignore_trace]
    key: Rc<Lease>,
}

impl Registry {
    pub(super) fn sweep(&self) {
        self.imports
            .borrow_mut()
            .retain(|(k, _)| k.strong_count() != 0);
        self.exports
            .borrow_mut()
            .retain(|(k, _)| k.strong_count() != 0);
    }

    fn original(&self, lease: &Rc<Lease>) -> Option<JsObject> {
        let weak = Rc::downgrade(lease);
        self.exports
            .borrow()
            .iter()
            .find(|(k, _)| k.ptr_eq(&weak))
            .map(|(_, v)| v.clone())
    }
}

// A returned reference to an object originally supplied by this caller
// must have the same identity as the object passed to the other window.
fn imported(ctx: &mut Context, object: &JsObject) -> Option<Rc<Lease>> {
    let rt = runtime(ctx);
    let items = rt.peers.imports.borrow();
    items.iter().find_map(|(key, wrapper)| {
        let lease = key.upgrade()?;
        let original = rt.weak_deref(wrapper, ctx)?;
        JsObject::equals(object, &original).then_some(lease)
    })
}

fn bound_context(ctx: &Context, key: &Lease) -> JsResult<Rc<RefCell<Context>>> {
    let rt = runtime(ctx);
    let tree = rt.page.frames.tree();
    let (generation, context) = tree
        .try_borrow()
        .map_err(|_| busy())?
        .same_origin_realm::<Context>(&rt.page, key.frame)
        .ok_or_else(gone)?;
    if key.epoch != generation {
        return Err(gone());
    }
    Ok(context)
}

fn bound_target(args: &[JsValue]) -> JsResult<Bound> {
    let object = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let binding = object
        .downcast_ref::<Bound>()
        .ok_or_else(illegal_invocation)?;
    Ok(binding.clone())
}

fn read_property(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(JsValue::undefined());
    }
    let name = property_key(key, ctx)?;
    let cell = bound_context(ctx, &binding.key)?;
    let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
    let object = runtime(&peer)
        .peers
        .original(&binding.key)
        .ok_or_else(gone)?;
    let result = object.get(name, &mut peer).map_err(failed)?;
    transfer_property(&mut peer, ctx, &result)
}

fn write_property(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(false.into());
    }
    let name = property_key(key, ctx)?;
    let cell = bound_context(ctx, &binding.key)?;
    let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
    let object = runtime(&peer)
        .peers
        .original(&binding.key)
        .ok_or_else(gone)?;
    let value = transfer_property(ctx, &mut peer, arg(args, 2))?;
    bound_context(ctx, &binding.key)?;
    Ok(object
        .set(name, value, false, &mut peer)
        .map_err(failed)?
        .into())
}

fn invoke_property(
    this: &JsValue,
    args: &[JsValue],
    binding: &Bound,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let receiver = this.as_object().and_then(|obj| imported(ctx, &obj));
    let array = JsArray::from_iter(args.iter().cloned(), ctx);
    let data = encode(ctx, &array.into())?;
    let cell = bound_context(ctx, &binding.key)?;
    let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
    let runtime = runtime(&peer);
    let callable = runtime.peers.original(&binding.key).ok_or_else(gone)?;
    let owner = receiver
        .and_then(|key| runtime.peers.original(&key))
        .unwrap_or_else(|| peer.global_object());
    let array = decode(&mut peer, data)
        .map_err(failed)?
        .as_object()
        .ok_or_else(gone)?;
    let mut values = Vec::with_capacity(args.len());
    for i in 0..args.len() {
        values.push(array.get(i, &mut peer).map_err(failed)?);
    }
    let value = callable
        .call(&owner.into(), &values, &mut peer)
        .map_err(failed)?;
    transfer_property(&mut peer, ctx, &value)
}

/// Plain object properties and callbacks use a live checked proxy. Native
/// types and primitives still pass through the structured message codec.
fn transfer_property(from: &mut Context, to: &mut Context, value: &JsValue) -> JsResult<JsValue> {
    let Some(object) = value.as_object() else {
        let data = encode(from, value)?;
        return decode(to, data);
    };
    let source = runtime(from);
    let dest = runtime(to);
    if let Some(key) = imported(from, &object)
        && let Some(original) = dest.peers.original(&key)
    {
        return Ok(original.into());
    }
    if !(object.is_ordinary() || object.is_callable())
        || JsObject::equals(&object, &from.global_object())
    {
        let data = encode(from, value)?;
        return decode(to, data);
    }
    let frame = source.page.frames.id().ok_or_else(gone)?;
    let tree = dest.page.frames.tree();
    let (epoch, _) = tree
        .try_borrow()
        .map_err(|_| busy())?
        .same_origin_realm::<Context>(&dest.page, frame)
        .ok_or_else(gone)?;
    let key = {
        let mut exports = source.peers.exports.borrow_mut();
        exports.retain(|(k, _)| k.strong_count() != 0);
        let existing = exports.iter().find_map(|(k, v)| {
            if JsObject::equals(v, &object) {
                k.upgrade()
            } else {
                None
            }
        });
        if let Some(key) = existing {
            key
        } else {
            if exports.len() >= 8192 {
                return Err(type_error("Too many live window references"));
            }
            let key = Rc::new(Lease { frame, epoch });
            exports.push((Rc::downgrade(&key), object.clone()));
            key
        }
    };
    let weak = Rc::downgrade(&key);
    let prior = dest
        .peers
        .imports
        .borrow()
        .iter()
        .find(|(k, _)| k.ptr_eq(&weak))
        .map(|(_, v)| v.clone());
    if let Some(prior) = prior
        && let Some(wrapper) = dest.weak_deref(&prior, to)
    {
        return Ok(wrapper.into());
    }
    let binding = Bound { key };
    let wrapper = if object.is_callable() {
        let invoke = NativeFunction::from_copy_closure_with_captures(invoke_property, binding);
        function(to, invoke, "windowCallback", 0, false)
    } else {
        let target = JsObject::from_proto_and_data(
            Some(to.intrinsics().constructors().object().prototype()),
            binding,
        );
        JsProxy::builder(target)
            .get(read_property)
            .set(write_property)
            .build(to)?
            .into()
    };
    let ctor = dest
        .weak_ref
        .borrow()
        .as_ref()
        .map(|(c, _)| c.clone())
        .ok_or_else(gone)?;
    let reference = ctor.construct(&[wrapper.clone().into()], None, to)?;
    let mut imports = dest.peers.imports.borrow_mut();
    imports.retain(|(k, _)| k.strong_count() != 0 && !k.ptr_eq(&weak));
    imports.push((weak, reference));
    Ok(wrapper.into())
}

// Cross-origin Location exposes only replacement navigation and an href
// setter. Check the current document before exposing a property descriptor
// as well as before invoking an accessor. Keep the permission check in Rust.
pub(super) fn location_proxy(target: JsObject, ctx: &mut Context) -> JsResult<JsObject> {
    fn check(
        args: &[JsValue],
        ctx: &mut Context,
        permit: &[&str],
    ) -> JsResult<(JsObject, PropertyKey)> {
        let object = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
        let key = arg(args, 1);
        let id = object
            .downcast_ref::<ObjectWrapper>()
            .ok_or_else(illegal_invocation)?
            .id;
        let rt = runtime(ctx);
        let allowed = key.as_symbol().is_some_and(|s| s == rt.target_symbol)
            || trap_key(key).is_some_and(|name| permit.contains(&name.as_str()))
            || catpaw_web::frames::location_readable(&rt.page, id);
        if !allowed {
            return Err(exception_to_js(
                Exception::security("Cross-origin location access is restricted"),
                ctx,
            ));
        }
        Ok((object, property_key(key, ctx)?))
    }
    Ok(JsProxy::builder(target)
        .get(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &["replace", "then"])?;
            if arg(args, 1)
                .as_symbol()
                .is_some_and(|s| s == runtime(ctx).target_symbol)
            {
                return Ok(obj.into());
            }
            obj.get(key, ctx)
        })
        .set(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &["href"])?;
            Ok(obj.set(key, arg(args, 2).clone(), false, ctx)?.into())
        })
        .has(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &["replace", "href", "then"])?;
            Ok(obj.has_property(key, ctx)?.into())
        })
        .get_own_property_descriptor(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &["replace", "href", "then"])?;
            Ok(own_descriptor(&obj, &key, ctx)?
                .map(JsValue::from)
                .unwrap_or_default())
        })
        .define_property(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &[])?;
            let desc = arg(args, 2).to_property_descriptor(ctx)?;
            Ok(obj.define_property_or_throw(key, desc, ctx).is_ok().into())
        })
        .delete_property(|_, args, ctx| {
            let (obj, key) = check(args, ctx, &[])?;
            Ok(obj.delete_property_or_throw(key, ctx).is_ok().into())
        })
        .build(ctx)?
        .into())
}
