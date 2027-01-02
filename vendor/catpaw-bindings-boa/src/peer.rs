//! Access to author globals in an active same-origin browsing context.
//! Revalidate the two principals for every operation. No JS object or
//! exception from a peer is installed directly in the calling realm.
use super::*;
use catpaw_js::MessagePacket;

fn endpoint(ctx: &mut Context, id: ObjectId) -> Option<(u64, Rc<RefCell<Context>>)> {
    let rt = runtime(ctx);
    let frame = catpaw_web::frames::frame_of_window(&rt.page, WindowRef::Remote(id))?;
    rt.page.frames.ensure_initial_window(&rt.page, frame);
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
/// Preserve DOMException identity between active same-origin documents.
/// Use the creating realm's original WeakMap predicate. Reading .name or
/// .message, even for type detection, can run an author getter.
fn relay(error: JsError, peer: &mut Context, ctx: &mut Context) -> JsError {
    if let Some(value) = error.as_opaque()
        && value.is_object()
        && let Some(check) = runtime(peer)
            .prelude
            .borrow()
            .as_ref()
            .map(|p| p.is_dom_exception.clone())
        && check
            .call(&JsValue::undefined(), std::slice::from_ref(value), peer)
            .is_ok_and(|v| v.to_boolean())
    {
        return match transfer_property(peer, ctx, value) {
            Ok(wrapper) => JsError::from_opaque(wrapper),
            Err(e) => e,
        };
    }
    failed(error)
}

fn failed(error: JsError) -> JsError {
    use boa_engine::JsNativeError;
    use boa_engine::builtins::error::{Error, ErrorKind};
    // Never read a thrown object's name or message. Those can be accessors.
    let tag = error
        .as_opaque()
        .and_then(JsValue::as_object)
        .and_then(|o| o.downcast_ref::<Error>().map(|e| e.error_kind()));
    let native = error.as_native();
    let kind = if tag == Some(ErrorKind::Range) || native.is_some_and(|e| e.is_range()) {
        JsNativeError::range()
    } else if tag == Some(ErrorKind::Syntax) || native.is_some_and(|e| e.is_syntax()) {
        JsNativeError::syntax()
    } else if tag == Some(ErrorKind::Reference) || native.is_some_and(|e| e.is_reference()) {
        JsNativeError::reference()
    } else {
        JsNativeError::typ()
    };
    kind.with_message("The operation failed in the other window")
        .into()
}

// A synchronous call A -> B can invoke a callback B -> A before the
// outer realm has returned its RefCell borrow. Reborrow only the exact
// suspended context, after checking its active document and generation.
// This scoped borrow cannot be retained by either JS realm.
scoped_tls_hkt::scoped_thread_local!(static mut SUSPENDED: Context);
thread_local! {static DEPTH: std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}

fn borrow_context<T>(
    cell: &RefCell<Context>,
    f: impl FnOnce(&mut Context) -> JsResult<T>,
) -> JsResult<T> {
    if let Ok(mut context) = cell.try_borrow_mut() {
        return f(&mut context);
    }
    if !SUSPENDED.is_set() {
        return Err(busy());
    }
    SUSPENDED.with(|ctx| {
        if std::ptr::eq(ctx, cell.as_ptr()) {
            f(ctx)
        } else {
            Err(busy())
        }
    })
}

fn suspend<T>(ctx: &mut Context, call: impl FnOnce() -> JsResult<T>) -> JsResult<T> {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            DEPTH.with(|v| v.set(v.get() - 1));
        }
    }
    if DEPTH.with(|v| v.get()) >= 32 {
        return Err(boa_engine::JsNativeError::range()
            .with_message("Too many nested window calls")
            .into());
    }
    DEPTH.with(|v| v.set(v.get() + 1));
    let _guard = Guard;
    SUSPENDED.set(ctx, call)
}

pub(crate) fn notify_before_unload(ctx: &mut Context, target: ObjectId) {
    let Some((epoch, cell)) = endpoint(ctx, target) else {
        return;
    };
    let _ = borrow_context(&cell, |peer| {
        if endpoint(ctx, target).is_none_or(|(now, _)| now != epoch) {
            return Ok(());
        }
        suspend(ctx, || {
            with_cx(peer, catpaw_web::frames::before_unload);
            Ok(())
        })
    });
}

/// Window.reportError may be borrowed by another active same-origin
/// global. Dispatch synchronously there, retaining the original value.
pub(super) fn report_error(ctx: &mut Context, id: ObjectId, value: &JsValue) -> JsResult<JsValue> {
    use catpaw_web::generated::WindowOrWorkerGlobalScopeImpl;
    let (epoch, cell) = endpoint(ctx, id).ok_or_else(gone)?;
    borrow_context(&cell, |peer| {
        let transferred = transfer_property(ctx, peer, value)?;
        if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
            return Err(gone());
        }
        let value = value_from_js(&transferred, peer)?;
        suspend(ctx, || {
            with_cx(peer, |cx| catpaw_web::Web::report_error(cx, value))
                .map_err(|e| failed(exception_to_js(e, peer)))?;
            Ok(JsValue::undefined())
        })
    })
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
        if matches!(
            name.as_str(),
            "innerWidth"
                | "innerHeight"
                | "outerWidth"
                | "outerHeight"
                | "screenX"
                | "screenY"
                | "screenTop"
                | "screenLeft"
        ) {
            let rt = runtime(ctx);
            if let Some(frame) =
                catpaw_web::frames::frame_of_window(&rt.page, WindowRef::Remote(id))
                && let Some(value) = rt
                    .page
                    .frames
                    .tree()
                    .borrow()
                    .initial_metric(&rt.page, frame, &name)
            {
                return Ok(JsValue::from(value));
            }
        }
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
    borrow_context(&cell, |peer| {
        let global = peer.global_object();
        let result = suspend(ctx, || {
            // Window inherits EventTarget methods and several Web IDL
            // accessors. A normal [[Get]] also handles named properties.
            global.get(key.clone(), peer)
        });
        if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
            return Err(gone());
        }
        let value = result.map_err(|e| relay(e, peer, ctx))?;
        let result = transfer_property(peer, ctx, &value)?;
        // The private document interface assembled by frame_document_api
        // runs in the source realm. Detached nodes created via the view's
        // createElement/cloneNode live in the embedding arena, however. Give
        // its fragment factory the same owner so insertion preserves node
        // identity, rather than passing a foreign proxy to Node.appendChild.
        if target.prototype().is_none() && key == js_string!("\0document.children") {
            let Some(doc) = with_cx(ctx, |cx| catpaw_web::frames::checked_document(cx, id))
                .map_err(|e| exception_to_js(e, ctx))?
            else {
                return Err(gone());
            };
            // Non-HTML XML documents have no HTML document named-property
            // view. Keep root, child list and factories together in their
            // local document, as for createElementNS and querySelector.
            let local_xml = with_cx(ctx, |cx| {
                let dom = cx.dom();
                dom.document_data_of(doc).is_some_and(|d| d.is_xml)
                    && !dom
                        .child_elements(doc)
                        .any(|el| dom.is_html_element(el, "html"))
            });
            if local_xml {
                return Ok(JsValue::undefined());
            }
            let api = new_plain_object(ctx);
            api.set_prototype(result.as_object());
            let create = NativeFunction::from_copy_closure(move |_, _, ctx| {
                if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
                    return Err(gone());
                }
                ret(
                    with_cx(ctx, |cx| {
                        <catpaw_web::Web as catpaw_web::generated::DocumentImpl>::create_document_fragment(cx, doc)
                    }),
                    ctx,
                )
            });
            api.create_data_property_or_throw(
                js_string!("createDocumentFragment"),
                function(ctx, create, "createDocumentFragment", 0, false),
                ctx,
            )?;
            return Ok(api.into());
        }
        Ok(result)
    })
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
    borrow_context(&cell, |peer| {
        let copy = transfer_property(ctx, peer, value)?;
        if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
            return Err(gone());
        }
        let global = peer.global_object();
        let result = suspend(ctx, || {
            global.set(key, copy, false, peer).map(JsValue::from)
        });
        if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
            return Err(gone());
        }
        result.map_err(|e| relay(e, peer, ctx))
    })
}

// Each source realm owns its JS handles. Receivers keep only a lease
// identifying a value and the originating browsing context. A navigation
// replaces the registry and invalidates old leases, even at the same URL.
#[derive(Default)]
pub(super) struct Registry {
    exports: RefCell<HashMap<usize, (std::rc::Weak<Lease>, JsObject)>>,
    imports: RefCell<Imports>,
    additions: Cell<u16>,
}

#[derive(Default)]
struct Imports {
    // Only the exporting side holds the original strongly. Lookup in
    // either direction must not keep a destination wrapper alive.
    leases: HashMap<usize, Imported>,
    wrappers: HashMap<usize, usize>,
}

struct Imported {
    source: std::rc::Weak<Lease>,
    reference: JsObject,
    wrapper_id: usize,
}

fn object_id(object: &JsObject) -> usize {
    // This is the same identity used in JsObject's Hash implementation.
    // Never dereference a saved address. An import can outlive its weak
    // target, so always confirm against the live JS object after lookup.
    std::ptr::from_ref(object.as_ref()).addr()
}

struct Lease {
    object_id: usize,
    inactive_noop: bool,
    database_method: Option<usize>,
    request_done: Option<Rc<Cell<bool>>>,
    frame: catpaw_web::frames::FrameId,
    epoch: u64,
}

#[derive(Clone, Trace, Finalize, JsData)]
struct Bound {
    // Contains only identifiers and native scalar state, with no GC values.
    #[unsafe_ignore_trace]
    key: Rc<Lease>,
}

impl Registry {
    fn added(&self) {
        let additions = self.additions.get() + 1;
        if additions >= 512 {
            self.sweep();
        } else {
            self.additions.set(additions);
        }
    }

    pub(super) fn sweep(&self) {
        self.additions.set(0);
        let mut imports = self.imports.borrow_mut();
        let Imports { leases, wrappers } = &mut *imports;
        leases.retain(|_, entry| entry.source.strong_count() != 0);
        wrappers.retain(|id, key| leases.get(key).is_some_and(|entry| entry.wrapper_id == *id));
        self.exports
            .borrow_mut()
            .retain(|_, (key, _)| key.strong_count() != 0);
    }

    fn original(&self, lease: &Rc<Lease>) -> Option<JsObject> {
        let exports = self.exports.borrow();
        let (key, object) = exports.get(&lease.object_id)?;
        std::ptr::eq(key.as_ptr(), Rc::as_ptr(lease)).then(|| object.clone())
    }

    fn remember_import(&self, weak: std::rc::Weak<Lease>, wrapper: &JsObject, reference: JsObject) {
        self.added();
        let id = object_id(wrapper);
        let key = weak.as_ptr().addr();
        let mut imports = self.imports.borrow_mut();
        let old = imports.leases.insert(
            key,
            Imported {
                source: weak,
                reference,
                wrapper_id: id,
            },
        );
        if let Some(old) = old
            && imports.wrappers.get(&old.wrapper_id) == Some(&key)
        {
            imports.wrappers.remove(&old.wrapper_id);
        }
        imports.wrappers.insert(id, key);
    }
}

// A returned reference to an object originally supplied by this caller
// must have the same identity as the object passed to the other window.
fn imported(ctx: &mut Context, object: &JsObject) -> Option<Rc<Lease>> {
    let rt = runtime(ctx);
    let (lease, reference) = {
        let imports = rt.peers.imports.borrow();
        let entry = imports
            .leases
            .get(imports.wrappers.get(&object_id(object))?)?;
        (entry.source.upgrade()?, entry.reference.clone())
    };
    let original = rt.weak_deref(&reference, ctx)?;
    JsObject::equals(object, &original).then_some(lease)
}

/// Resolve a DOM node through live same-origin handles only. A sibling
/// frame can receive a handle forwarded through the parent. Check every
/// realm and generation again and retain no cross-realm JS values.
fn node_owner(
    ctx: &mut Context,
    key: &Rc<Lease>,
    depth: u8,
) -> JsResult<Option<(Rc<PageState>, NodeId)>> {
    if depth >= 8 {
        return Err(busy());
    }
    let cell = bound_context(ctx, key)?;
    borrow_context(&cell, |peer| {
        let rt = runtime(peer);
        let element = rt.peers.original(key).ok_or_else(gone)?;
        if let Some(next) = imported(peer, &element) {
            return node_owner(peer, &next, depth + 1);
        }
        Ok(match direct_native(&element) {
            Some(Native::Node(id, _)) => Some((rt.page.clone(), id)),
            _ => None,
        })
    })
}

pub(super) fn compare_node(
    ctx: &mut Context,
    this: &JsValue,
    other: &JsValue,
    name: &str,
) -> JsResult<Option<bool>> {
    let Some(remote) = other.as_object().and_then(|o| imported(ctx, &o)) else {
        return Ok(None);
    };
    let id = this_node(this, I::Node, ctx)?;
    let Some((peer, target)) = node_owner(ctx, &remote, 0)? else {
        return Ok(None);
    };
    let local = runtime(ctx);
    let left = local.page.dom.try_borrow().map_err(|_| busy())?;
    let right = peer.dom.try_borrow().map_err(|_| busy())?;
    if !left.contains(id) || !right.contains(target) {
        return Err(gone());
    }
    let same = Rc::ptr_eq(&local.page.dom, &peer.dom);
    Ok(Some(match name {
        "isEqualNode" => catpaw_web::nodes_equal(&left, id, &right, target),
        "isSameNode" => same && id == target,
        "contains" => same && (id == target || right.ancestors(target).any(|a| a == id)),
        _ => return Ok(None),
    }))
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
    let object = if object.is_array() {
        object.prototype().ok_or_else(illegal_invocation)?
    } else {
        object
    };
    let binding = object
        .downcast_ref::<Bound>()
        .ok_or_else(illegal_invocation)?;
    Ok(binding.clone())
}

/// Preserve the prototype identity of objects returned by another active
/// document. Intrinsics use the receiving context's existing per-frame
/// realm. User prototypes stay behind the same checked wrapper as instances.
fn peer_prototype(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let cell = bound_context(ctx, &binding.key)?;
    let (value, builtin) = borrow_context(&cell, |peer| {
        let native = runtime(peer);
        let object = native.peers.original(&binding.key).ok_or_else(gone)?;
        let proto = suspend(ctx, || object.observed_prototype(peer).map_err(failed))?;
        bound_context(ctx, &binding.key)?;
        let Some(proto) = proto else {
            return Ok((JsValue::null(), None));
        };
        let intrinsics = peer.intrinsics().constructors();
        for (name, ctor) in [
            ("Object", intrinsics.object()),
            ("Array", intrinsics.array()),
            ("Promise", intrinsics.promise()),
            ("Error", intrinsics.error()),
            ("TypeError", intrinsics.type_error()),
            ("RangeError", intrinsics.range_error()),
        ] {
            if JsObject::equals(&proto, &ctor.prototype()) {
                return Ok((JsValue::null(), Some(name)));
            }
        }
        let dom = native
            .prelude
            .borrow()
            .as_ref()
            .map(|p| p.dom_exception.clone());
        if let Some(ctor) = dom {
            let parent = suspend(ctx, || {
                ctor.get(js_string!("prototype"), peer).map_err(failed)
            })?;
            bound_context(ctx, &binding.key)?;
            if parent
                .as_object()
                .is_some_and(|p| JsObject::equals(&p, &proto))
            {
                return Ok((JsValue::null(), Some("DOMException")));
            }
        }
        Ok((transfer_property(peer, ctx, &proto.into())?, None))
    })?;
    let Some(name) = builtin else {
        return Ok(value);
    };
    let rt = runtime(ctx);
    let target = with_cx(ctx, |cx| {
        catpaw_web::frames::window_of(cx, binding.key.frame)
    });
    let WindowRef::Remote(id) = target else {
        return Err(gone());
    };
    let doc = with_cx(ctx, |cx| catpaw_web::frames::window_document(cx, id))
        .map_err(|e| exception_to_js(e, ctx))?
        .ok_or_else(gone)?;
    let window = rt.wrap_object(id, ctx)?;
    let frame = frame_bindings(ctx, &rt, doc, &window)?;
    let ctor = if name == "DOMException" {
        frame.dom_exception
    } else {
        frame
            .global
            .get(JsString::from(name), ctx)?
            .as_object()
            .ok_or_else(gone)?
    };
    let proto = ctor.get(js_string!("prototype"), ctx)?;
    bound_context(ctx, &binding.key)?;
    Ok(proto)
}

fn read_property(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let key = arg(args, 1);
    // A previously exported IDBRequest remains a request when its frame
    // is removed. Reuse only its status, without entering a discarded
    // realm. A navigated frame still has to pass the normal epoch check.
    if let Some(done) = &binding.key.request_done
        && key
            .as_string()
            .is_some_and(|name| name == js_string!("readyState"))
        && runtime(ctx)
            .page
            .frames
            .tree()
            .try_borrow()
            .is_ok_and(|tree| !tree.contains(binding.key.frame))
    {
        return Ok(if done.get() {
            js_string!("done")
        } else {
            js_string!("pending")
        }
        .into());
    }
    let cell = bound_context(ctx, &binding.key)?;
    if let Some(symbol) = key.as_symbol() {
        if symbol != JsSymbol::iterator() {
            return Ok(JsValue::undefined());
        }
        // Indexed Web IDL collections share Array.prototype.values in
        // their own realm. Use the equivalent local intrinsic on the
        // checked wrapper so each iteration step revalidates the lease
        // and reads live indices. Respect replacement methods and getters.
        return borrow_context(&cell, |peer| {
            let object = runtime(peer)
                .peers
                .original(&binding.key)
                .ok_or_else(gone)?;
            let result = suspend(ctx, || object.get(symbol, peer));
            bound_context(ctx, &binding.key)?;
            let method = result.map_err(|e| relay(e, peer, ctx))?;
            let values = peer.intrinsics().objects().array_prototype_values();
            if method.with_object(|function| JsObject::equals(function, &values)) == Some(true) {
                return Ok(ctx.intrinsics().objects().array_prototype_values().into());
            }
            transfer_property(peer, ctx, &method)
        });
    }
    let name = property_key(key, ctx)?;
    borrow_context(&cell, |peer| {
        let object = runtime(peer)
            .peers
            .original(&binding.key)
            .ok_or_else(gone)?;
        let result = suspend(ctx, || object.get(name, peer));
        bound_context(ctx, &binding.key)?;
        let value = result.map_err(|e| relay(e, peer, ctx))?;
        transfer_property(peer, ctx, &value)
    })
}

fn has_property(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let cell = bound_context(ctx, &binding.key)?;
    let key = arg(args, 1);
    // A presence check must not invoke an iterator getter.
    if key
        .as_symbol()
        .is_some_and(|symbol| symbol != JsSymbol::iterator())
    {
        return Ok(false.into());
    }
    let name = property_key(key, ctx)?;
    borrow_context(&cell, |peer| {
        let object = runtime(peer)
            .peers
            .original(&binding.key)
            .ok_or_else(gone)?;
        let result = suspend(ctx, || object.has_property(name, peer).map_err(failed))?;
        bound_context(ctx, &binding.key)?;
        Ok(result.into())
    })
}

fn peer_keys(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let cell = bound_context(ctx, &binding.key)?;
    borrow_context(&cell, |peer| {
        let object = runtime(peer)
            .peers
            .original(&binding.key)
            .ok_or_else(gone)?;
        let keys = suspend(ctx, || object.own_property_keys(peer).map_err(failed))?;
        let keys = keys.into_iter().filter_map(|k| match k {
            PropertyKey::String(s) => Some(JsValue::from(s)),
            PropertyKey::Index(i) => Some(JsValue::from(JsString::from(i.get().to_string()))),
            PropertyKey::Symbol(_) => None,
        });
        Ok(JsArray::from_iter(keys, ctx).into())
    })
}

fn peer_descriptor(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let cell = bound_context(ctx, &binding.key)?;
    let name = property_key(arg(args, 1), ctx)?;
    borrow_context(&cell, |peer| {
        let object = runtime(peer)
            .peers
            .original(&binding.key)
            .ok_or_else(gone)?;
        let Some(desc) = suspend(ctx, || own_descriptor(&object, &name, peer).map_err(failed))?
        else {
            return Ok(JsValue::undefined());
        };
        let array_length = object.is_array() && name == PropertyKey::from(js_string!("length"));
        let result = new_plain_object(ctx);
        for field in ["enumerable", "writable", "value", "get", "set"] {
            let key = JsString::from(field);
            if desc.has_own_property(key.clone(), peer).map_err(failed)? {
                let v = desc.get(key.clone(), peer).map_err(failed)?;
                let local = transfer_property(peer, ctx, &v)?;
                result.create_data_property_or_throw(key, local, ctx)?;
            }
        }
        result.create_data_property_or_throw(js_string!("configurable"), !array_length, ctx)?;
        Ok(result.into())
    })
}

fn write_property(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let binding = bound_target(args)?;
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(false.into());
    }
    let name = property_key(key, ctx)?;
    let cell = bound_context(ctx, &binding.key)?;
    borrow_context(&cell, |peer| {
        let object = runtime(peer)
            .peers
            .original(&binding.key)
            .ok_or_else(gone)?;
        let value = transfer_property(ctx, peer, arg(args, 2))?;
        bound_context(ctx, &binding.key)?;
        let result = suspend(ctx, || {
            object.set(name, value, false, peer).map(JsValue::from)
        });
        bound_context(ctx, &binding.key)?;
        result.map_err(|e| relay(e, peer, ctx))
    })
}

fn invoke_property(
    this: &JsValue,
    args: &[JsValue],
    binding: &Bound,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    invoke(this, args, binding, ctx, None)
}

// In Boa a constructable native function receives newTarget instead of
// the receiver. The apply trap preserves thisArg for ordinary calls.
fn apply_callable(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = arg(args, 0).as_object().ok_or_else(illegal_invocation)?;
    let args_list = JsArray::from_object(arg(args, 2).as_object().ok_or_else(illegal_invocation)?)?;
    let count = args_list.length(ctx)?;
    let mut forwarded = Vec::with_capacity(count as usize + 1);
    forwarded.push(arg(args, 1).clone());
    for i in 0..count {
        forwarded.push(args_list.at(i as i64, ctx)?);
    }
    target.call(&JsValue::undefined(), &forwarded, ctx)
}

// When the caller supplies an independent newTarget, resolve its prototype
// in the caller before constructing the object in the exporting window.
// A primitive prototype selects the intrinsic in the newTarget's realm.
// Use the engine's GetFunctionRealm for bound functions and proxies without
// invoking the user's prototype getter twice.
fn wasm_prototype(ctx: &mut Context, target: &JsObject, key: &str) -> JsResult<JsValue> {
    let proto = target.get(js_string!("prototype"), ctx)?;
    if proto.is_object() {
        return Ok(proto);
    }
    let rt = runtime(ctx);
    let frame = if let Some(lease) = imported(ctx, target) {
        bound_context(ctx, &lease)?;
        Some(lease.frame)
    } else {
        let probe = JsProxy::builder(target.clone())
            .get(|_, _, _| Ok(JsValue::undefined()))
            .build(ctx)?;
        let object = ctx
            .intrinsics()
            .constructors()
            .object()
            .constructor()
            .clone();
        let proto = object
            .construct(&[], Some(&probe.into()), ctx)?
            .prototype()
            .ok_or_else(gone)?;
        if JsObject::equals(
            &proto,
            &ctx.intrinsics().constructors().object().prototype(),
        ) {
            return wasm::default_prototype(ctx, key);
        }
        rt.frame_intrinsics
            .borrow()
            .iter()
            .find_map(|(&doc, view)| {
                if !JsObject::equals(&proto, &view.global.prototype()?) {
                    return None;
                }
                let element = rt.page.frames.document_owner(doc)?;
                rt.page.frames.child_of(element)
            })
    }
    .ok_or_else(gone)?;
    let WindowRef::Remote(id) = with_cx(ctx, |cx| catpaw_web::frames::window_of(cx, frame)) else {
        return Err(gone());
    };
    let (epoch, cell) = endpoint(ctx, id).ok_or_else(gone)?;
    borrow_context(&cell, |source| {
        let proto = wasm::default_prototype(source, key)?;
        if endpoint(ctx, id).is_none_or(|(now, _)| now != epoch) {
            return Err(gone());
        }
        transfer_property(source, ctx, &proto)
    })
}

fn invoke_constructable(
    new_target: &JsValue,
    args: &[JsValue],
    binding: &Bound,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if new_target.is_undefined() {
        let (this, values) = args.split_first().ok_or_else(illegal_invocation)?;
        invoke(this, values, binding, ctx, None)
    } else {
        invoke(
            &JsValue::undefined(),
            args,
            binding,
            ctx,
            new_target.as_object(),
        )
    }
}

fn invoke(
    this: &JsValue,
    args: &[JsValue],
    binding: &Bound,
    ctx: &mut Context,
    new_target: Option<JsObject>,
) -> JsResult<JsValue> {
    if new_target.is_none()
        && let Some(slot) = binding.key.database_method
        && let Some(local) = indexed_db::local_method(ctx, this, slot)?
    {
        return local.call(this, args, ctx);
    }
    let receiver = this.as_object().and_then(|obj| imported(ctx, &obj));
    let cell = match bound_context(ctx, &binding.key) {
        Ok(cell) => cell,
        Err(_) if binding.key.inactive_noop => return Ok(JsValue::undefined()),
        Err(error) => return Err(error),
    };
    let mut prototype = None;
    if let Some(target) = &new_target
        && !imported(ctx, target).is_some_and(|lease| Rc::ptr_eq(&lease, &binding.key))
    {
        let key = borrow_context(&cell, |peer| {
            let callable = runtime(peer)
                .peers
                .original(&binding.key)
                .ok_or_else(gone)?;
            Ok(wasm::constructor_key(peer, &callable))
        })?;
        if let Some(key) = key {
            prototype = Some((key, wasm_prototype(ctx, target, key)?));
            bound_context(ctx, &binding.key)?;
        }
    }
    borrow_context(&cell, |peer| {
        let rt = runtime(peer);
        let callable = rt.peers.original(&binding.key).ok_or_else(gone)?;
        let owner = receiver
            .and_then(|key| rt.peers.original(&key))
            .unwrap_or_else(|| peer.global_object());
        let values = args
            .iter()
            .map(|v| transfer_property(ctx, peer, v))
            .collect::<JsResult<Vec<_>>>()?;
        bound_context(ctx, &binding.key)?;
        // Forward only a checked wrapper, never a raw cross-context handle.
        let surrogate = if let Some((_, proto)) = &prototype {
            let proto = transfer_property(ctx, peer, proto)?;
            let target = function(
                peer,
                NativeFunction::from_fn_ptr(|_, _, _| Err(illegal_invocation())),
                "",
                0,
                true,
            );
            target.insert_property(js_string!("prototype"), hidden_descriptor(proto));
            Some(target)
        } else {
            None
        };
        let previous = peer.deadline();
        let limit = previous.into_iter().chain(ctx.deadline()).min();
        peer.set_deadline(limit);
        let result = suspend(ctx, || {
            if new_target.is_some() {
                callable
                    .construct(&values, surrogate.as_ref(), peer)
                    .map(JsValue::from)
            } else {
                callable.call(&owner.into(), &values, peer)
            }
        });
        peer.set_deadline(previous);
        bound_context(ctx, &binding.key)?;
        let value = result.map_err(|e| relay(e, peer, ctx))?;
        let result = transfer_property(peer, ctx, &value)?;
        // Modules cross this bridge by structured clone, which creates
        // a fresh local module with the receiving realm's default prototype.
        if let Some(("originalWasmModule", proto)) = &prototype {
            result
                .as_object()
                .ok_or_else(illegal_invocation)?
                .set_prototype(proto.as_object());
        }
        Ok(result)
    })
}

/// Same-origin DOM and author objects remain live in their source realm.
/// Non-platform data types still use the structured message codec.
fn transfer_property(from: &mut Context, to: &mut Context, value: &JsValue) -> JsResult<JsValue> {
    let Some(object) = value.as_object() else {
        // Same-agent function calls pass primitives by value. They have
        // no realm-specific prototype or mutable properties. Routing them
        // through message serialization can observe the caller's modified
        // intrinsics and loses symbol identity. Objects still pass through
        // the checked window wrappers or structured clone below.
        return Ok(value.clone());
    };
    let source = runtime(from);
    let dest = runtime(to);
    if let Some(key) = imported(from, &object)
        && let Some(original) = dest.peers.original(&key)
    {
        return Ok(original.into());
    }
    // Looking for a platform-object marker on a user Proxy would run
    // its get trap even before script reads a property.
    let proxy = JsProxy::from_object(object.clone()).is_ok();
    if proxy
        && let Some(frame) = source.page.frames.find_proxy(|id| {
            source
                .live_wrapper(id, from)
                .is_some_and(|wrapper| JsObject::equals(&wrapper, &object))
        })
    {
        return with_cx(to, |cx| catpaw_web::frames::window_of(cx, frame)).into_js(to);
    }
    let native = if proxy {
        None
    } else {
        source.native_of(&object, from)
    };
    if matches!(native, Some(Native::Window)) {
        let frame = source.page.frames.id().ok_or_else(gone)?;
        return with_cx(to, |cx| catpaw_web::frames::window_of(cx, frame)).into_js(to);
    }
    // For a child returning its active document use the caller's
    // existing view. This also preserves the target of unload events.
    if source.page.dom.try_borrow().is_ok_and(|dom| {
        source
            .nodes
            .borrow()
            .get(&dom.document())
            .is_some_and(|slot| JsObject::equals(&slot.wrapper, &object))
    }) && let Some(frame) = source.page.frames.id()
        && dest.page.frames.element_of(frame).is_some()
        && dest
            .page
            .frames
            .tree()
            .borrow()
            .same_origin_realm::<Context>(&dest.page, frame)
            .is_some_and(|(_, peer)| std::ptr::eq(peer.as_ptr(), from))
    {
        let view = with_cx(to, |cx| {
            let WindowRef::Remote(id) = catpaw_web::frames::window_of(cx, frame) else {
                return None;
            };
            catpaw_web::frames::checked_document(cx, id).ok().flatten()
        });
        if let Some(view) = view {
            return view.into_js(to);
        }
    }
    // Retain thenables in their realm. Wrapping the promise lets then()
    // deliver settled values through the normal checked callback bridge.
    let live = matches!(native, Some(Native::Node(..) | Native::Object(..)))
        || object.is::<boa_engine::builtins::error::Error>()
        || JsPromise::from_object(object.clone()).is_ok();
    if !(proxy || object.is_ordinary() || object.is_callable() || object.is_array() || live) {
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
    let id = object_id(&object);
    let existing = source
        .peers
        .exports
        .borrow()
        .get(&id)
        .and_then(|(weak, stored)| {
            if JsObject::equals(stored, &object) {
                weak.upgrade()
            } else {
                None
            }
        });
    let key = if let Some(key) = existing {
        key
    } else {
        source.peers.added();
        if source.peers.exports.borrow().len() >= 8192 {
            source.peers.sweep();
        }
        if source.peers.exports.borrow().len() >= 8192 {
            return Err(type_error("Too many live window references"));
        }
        let inactive_noop = source
            .print_function
            .borrow()
            .as_ref()
            .is_some_and(|f| JsObject::equals(f, &object));
        let key = Rc::new(Lease {
            object_id: id,
            frame,
            epoch,
            inactive_noop,
            database_method: indexed_db::method_id(&source, &object),
            request_done: indexed_db::request_state(from, &source, &object),
        });
        source
            .peers
            .exports
            .borrow_mut()
            .insert(id, (Rc::downgrade(&key), object.clone()));
        key
    };
    let weak = Rc::downgrade(&key);
    let prior = dest
        .peers
        .imports
        .borrow()
        .leases
        .get(&weak.as_ptr().addr())
        .filter(|entry| entry.source.ptr_eq(&weak))
        .map(|entry| entry.reference.clone());
    if let Some(prior) = prior
        && let Some(wrapper) = dest.weak_deref(&prior, to)
    {
        return Ok(wrapper.into());
    }
    let binding = Bound { key };
    let wrapper = if object.is_constructor() {
        let invoke =
            NativeFunction::from_copy_closure_with_captures(invoke_constructable, binding.clone());
        let target = function(to, invoke, "windowConstructor", 0, true);
        // Reading a constructor's prototype is still an access to the
        // exporting window. Perform the origin and epoch checks on every
        // lookup, including after an accessor has run author code.
        let getter = NativeFunction::from_copy_closure_with_captures(
            |_, _, binding: &Bound, ctx| {
                let cell = bound_context(ctx, &binding.key)?;
                borrow_context(&cell, |peer| {
                    let original = runtime(peer)
                        .peers
                        .original(&binding.key)
                        .ok_or_else(gone)?;
                    let value = suspend(ctx, || {
                        original.get(js_string!("prototype"), peer).map_err(failed)
                    })?;
                    bound_context(ctx, &binding.key)?;
                    transfer_property(peer, ctx, &value)
                })
            },
            binding,
        );
        target.insert_property(
            js_string!("prototype"),
            PropertyDescriptor::builder()
                .get(function(to, getter, "get prototype", 0, false))
                .enumerable(false)
                .configurable(true)
                .build(),
        );
        JsProxy::builder(target)
            .apply(apply_callable)
            .build(to)?
            .into()
    } else if object.is_callable() {
        let invoke = NativeFunction::from_copy_closure_with_captures(invoke_property, binding);
        function(to, invoke, "windowCallback", 0, false)
    } else {
        let target = if object.is_array() {
            // Array.isArray and JSON serialization inspect the proxy target.
            // The private holder carries the lease, never any peer JS value.
            let holder = JsObject::from_proto_and_data(
                Some(to.intrinsics().constructors().array().prototype()),
                binding,
            );
            let target: JsObject = JsArray::new(to)?.into();
            target.set_prototype(Some(holder));
            target
        } else {
            JsObject::from_proto_and_data(
                Some(to.intrinsics().constructors().object().prototype()),
                binding,
            )
        };
        JsProxy::builder(target)
            .get(read_property)
            .get_prototype_of(peer_prototype)
            .has(has_property)
            .set(write_property)
            .own_keys(peer_keys)
            .get_own_property_descriptor(peer_descriptor)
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
    dest.peers.remember_import(weak, &wrapper, reference);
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
