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
    let Some((epoch, _)) = endpoint(ctx, id) else {
        return Ok(false.into());
    };
    let data = encode(ctx, value)?;
    let (current, cell) = endpoint(ctx, id).ok_or_else(gone)?;
    if current != epoch {
        return Err(gone());
    }
    let mut peer = cell.try_borrow_mut().map_err(|_| busy())?;
    let copy = decode(&mut peer, data).map_err(failed)?;
    let global = peer.global_object();
    Ok(global
        .set(key, copy, false, &mut peer)
        .map_err(failed)?
        .into())
}
