//! Present the active child document through the same checked peer handles
//! used for its nodes, range endpoints, lists, and exceptions.
use super::*;

#[path = "frame_cache.rs"]
mod frame_cache;

pub(super) fn frame_api(
    this: &JsValue,
    doc: NodeId,
    ctx: &mut Context,
) -> JsResult<Option<JsObject>> {
    const API: &str = "[[FrameDocument]]";
    let rt = runtime(ctx);
    if !rt.page.frames.has_document_mirror(doc) {
        return Ok(None);
    }
    let Some(el) = rt.page.frames.document_owner(doc) else {
        return Ok(None);
    };
    if let Some(value) = cached(this, API, ctx) {
        return Ok(value.as_object());
    }
    frame_cache::install(ctx);
    let Some(api) =
        crate::host::frame_document_api(ctx, doc, peer::read)?.and_then(|v| v.as_object())
    else {
        return Ok(None);
    };
    // Round-tripping the view through the same peer registry gives the
    // child a stable, unforgeable identity for its document as an argument.
    // Named-property getters can run with the proxy target as receiver.
    // Always register the public wrapper, never the underlying target.
    let wrapper = rt.wrap_node(doc, ctx);
    api.get(js_string!("bindView"), ctx)?
        .as_callable()
        .ok_or_else(illegal_invocation)?
        .call(&JsValue::undefined(), std::slice::from_ref(&wrapper), ctx)?;
    // Keep prototype and constructor lookup on relayed DOMExceptions in
    // agreement with the active child's constructor.
    if let Some(frame) = rt.page.frames.child_of(el) {
        let win = with_cx(ctx, |cx| catpaw_web::frames::window_of(cx, frame)).into_js(ctx)?;
        let view = frame_bindings(ctx, &rt, doc, &win)?;
        let ctor = api.get(js_string!("DOMException"), ctx)?;
        if let Some(ctor) = ctor.as_object() {
            ctor.define_property_or_throw(
                js_string!("name"),
                PropertyDescriptor::builder()
                    .value(js_string!("DOMException"))
                    .configurable(true)
                    .build(),
                ctx,
            )?;
            view.global
                .set(js_string!("DOMException"), ctor.clone(), false, ctx)?;
            if let Some(binding) = rt.frame_intrinsics.borrow_mut().get_mut(&doc) {
                binding.dom_exception = ctor;
            }
        }
    }
    cache(this, API, &api.clone().into(), ctx);
    Ok(Some(api))
}

pub(super) fn returned_document(value: &JsValue, ctx: &mut Context) -> Option<JsValue> {
    let obj = value.as_object()?;
    JsProxy::from_object(obj.clone()).ok()?;
    let rt = runtime(ctx);
    let doc = rt
        .nodes
        .borrow()
        .get(&rt.page.document())?
        .wrapper
        .clone()
        .into();
    let view = cached(&doc, "[[EmbeddingView]]", ctx)?.as_object()?;
    JsObject::equals(&view, &obj).then_some(doc)
}

/// The generic fast paths for tree mutations and document fragment
/// creation only accept local nodes. Document views operate in the source
/// arena, where the real Range and live child list reside.
pub(super) fn install(ctx: &Context, holder: &JsObject) {
    for (op, count) in [("insertBefore", 2), ("appendChild", 1)] {
        let insert = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let doc = this_node(this, I::Document, ctx)?;
            require_args(args, count, op)?;
            if native_value(&args[0], ctx).is_none()
                && let Some(api) = frame_api(this, doc, ctx)?
            {
                let method = api
                    .get(js_string!("insertBefore"), ctx)?
                    .as_callable()
                    .ok_or_else(illegal_invocation)?;
                let value = method.call(&api.into(), &args[..count], ctx)?;
                let rt = runtime(ctx);
                if let Some(el) = rt.page.frames.document_owner(doc) {
                    catpaw_web::frames::refresh_presented(&rt.page, el);
                }
                return Ok(value);
            }
            let node = if let Some(Native::Node(node, _)) = native_value(&args[0], ctx) {
                node
            } else if peer::compare_node(ctx, this, &args[0], "isSameNode")?.is_some()
                && let Some(element) = args[0].as_object()
                && let owner = element.get(js_string!("ownerDocument"), ctx)?
                && let Some(Native::Node(source, kind)) = native_value(&owner, ctx)
                && kind.is_a(I::Document)
                && let Some(api) = frame_api(&owner, source, ctx)?
                && let Some(copy) = crate::host::import_frame_element(ctx, doc, &api, &args[0])?
            {
                copy
            } else {
                node_from_js(&args[0], I::Node, ctx)?
            };
            let before = args
                .get(1)
                .filter(|v| count == 2 && !v.is_null_or_undefined())
                .map(|v| node_from_js(v, I::Node, ctx))
                .transpose()?;
            ret(
                with_cx(ctx, |cx| {
                    <Web as web::NodeImpl>::insert_before(cx, doc, node, before)
                }),
                ctx,
            )
        });
        holder.insert_property(
            JsString::from(op),
            method_descriptor(function(ctx, insert, op, count, false)),
        );
    }
    let remove = NativeFunction::from_copy_closure(|this, args, ctx| {
        let doc = this_node(this, I::Document, ctx)?;
        require_args(args, 1, "removeChild")?;
        let first = &args[0];
        if let Some(api) = frame_api(this, doc, ctx)? {
            let rt = runtime(ctx);
            let mut target = first.clone();
            if let Some(Native::Node(node, _)) = native_value(first, ctx) {
                let index = rt.page.dom.borrow().children(doc).position(|id| id == node);
                let Some(index) = index else {
                    return ret(
                        with_cx(ctx, |cx| {
                            <Web as web::NodeImpl>::remove_child(cx, doc, node)
                        }),
                        ctx,
                    );
                };
                target = api
                    .get(js_string!("childNodes"), ctx)?
                    .as_object()
                    .ok_or_else(illegal_invocation)?
                    .get(index, ctx)?;
            }
            let method = api
                .get(js_string!("removeChild"), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?;
            method.call(&api.into(), &[target], ctx)?;
            if let Some(el) = rt.page.frames.document_owner(doc) {
                catpaw_web::frames::refresh_presented(&rt.page, el);
            }
            return Ok(first.clone());
        }
        let node = node_from_js(first, I::Node, ctx)?;
        ret(
            with_cx(ctx, |cx| {
                <Web as web::NodeImpl>::remove_child(cx, doc, node)
            }),
            ctx,
        )
    });
    holder.insert_property(
        js_string!("removeChild"),
        method_descriptor(function(ctx, remove, "removeChild", 1, false)),
    );
    let create = NativeFunction::from_copy_closure(|this, _, ctx| {
        let doc = this_node(this, I::Document, ctx)?;
        if let Some(api) = frame_api(this, doc, ctx)? {
            let method = api
                .get(js_string!("createDocumentFragment"), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?;
            return method.call(&api.into(), &[], ctx);
        }
        ret(
            with_cx(ctx, |cx| {
                <Web as web::DocumentImpl>::create_document_fragment(cx, doc)
            }),
            ctx,
        )
    });
    holder.insert_property(
        js_string!("createDocumentFragment"),
        method_descriptor(function(ctx, create, "createDocumentFragment", 0, false)),
    );
    for name in [
        "doctype",
        "documentElement",
        "firstElementChild",
        "lastElementChild",
    ] {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            let doc = this_node(this, I::Document, ctx)?;
            if let Some(api) = frame_api(this, doc, ctx)? {
                let method = if name == "doctype" {
                    "doctype"
                } else {
                    "documentElement"
                };
                return api
                    .get(JsString::from(method), ctx)?
                    .as_callable()
                    .ok_or_else(illegal_invocation)?
                    .call(&api.into(), &[], ctx);
            }
            ret(
                with_cx(ctx, |cx| {
                    if name == "doctype" {
                        <Web as web::DocumentImpl>::doctype(cx, doc)
                    } else {
                        <Web as web::DocumentImpl>::document_element(cx, doc)
                    }
                }),
                ctx,
            )
        });
        holder.insert_property(
            JsString::from(name),
            PropertyDescriptor::builder()
                .get(function(ctx, get, &format!("get {name}"), 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
}

pub(super) fn equal_documents(
    ctx: &mut Context,
    this: &JsValue,
    first: &JsValue,
) -> JsResult<Option<bool>> {
    if runtime(ctx).page.frames.child_count() != 0 {
        let rt = runtime(ctx);
        if let Some(Native::Node(a, left)) = native_value(this, ctx)
            && left.is_a(I::Document)
            && let Some(Native::Node(b, right)) = native_value(first, ctx)
            && right.is_a(I::Document)
            && let Some(result) = catpaw_web::frames::equal_views(&rt.page, a, b)
        {
            return Ok(Some(result));
        }
        for object in [this, first] {
            if let Some(Native::Node(doc, kind)) = native_value(object, ctx)
                && kind.is_a(I::Document)
                && let Some(el) = rt.page.frames.document_owner(doc)
            {
                catpaw_web::frames::refresh_presented(&rt.page, el);
            }
        }
    }
    // Documents are named-property proxies. Their children have
    // direct node handles, so compare the ordered child subtrees
    // when the peer cannot directly unwrap the document itself.
    if let Some(Native::Node(doc, kind)) = native_value(this, ctx)
        && kind.is_a(I::Document)
        && let Some(other) = first.as_object()
        && JsProxy::from_object(other.clone()).is_ok()
        && runtime(ctx).native_of(&other, ctx).is_none()
        && other.get(js_string!("nodeType"), ctx)?.as_number() == Some(9.0)
    {
        let rt = runtime(ctx);
        let children = rt.page.dom.borrow().children(doc).collect::<Vec<_>>();
        let mut next = other.get(js_string!("firstChild"), ctx)?;
        for child in children {
            let node = rt.wrap_node(child, ctx);
            if peer::compare_node(ctx, &node, &next, "isEqualNode")? != Some(true) {
                return Ok(Some(false));
            }
            next = next
                .as_object()
                .ok_or_else(illegal_invocation)?
                .get(js_string!("nextSibling"), ctx)?;
        }
        return Ok(Some(next.is_null()));
    }
    Ok(None)
}
