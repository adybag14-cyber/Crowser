//! Attribute platform objects implement Node but are stored outside the
//! tree arena. Dispatch the inherited DOM operations on their live view.
//! Ordinary tree receivers keep the generated binding and its conversions.
use super::*;
use catpaw_web::{Web, generated as web};

fn attr(value: &JsValue) -> Option<ObjectId> {
    let object = value.as_object()?;
    let wrapper = object.downcast_ref::<ObjectWrapper>()?;
    (wrapper.iface == I::Attr).then_some(wrapper.id)
}

#[path = "extensions/frame_document.rs"]
mod frame_document;
use frame_document::{frame_api, returned_document};

pub(super) fn getter(ctx: &Context, holder: &JsObject, item: &AttrDef) -> bool {
    let name = item.name;
    if !matches!(
        name,
        "baseURI"
            | "isConnected"
            | "childNodes"
            | "firstChild"
            | "lastChild"
            | "nextSibling"
            | "previousSibling"
    ) {
        return false;
    }
    let original = item.getter;
    let get = NativeFunction::from_copy_closure(move |this, args, ctx| {
        if matches!(
            name,
            "firstChild" | "lastChild" | "nextSibling" | "previousSibling"
        ) && let Some(Native::Node(id, kind)) = this.with_object(direct_native).flatten()
            && !kind.is_a(I::Document)
        {
            return fast_node_link(id, name, ctx);
        }
        if matches!(name, "childNodes" | "firstChild" | "lastChild")
            && let Some(Native::Node(doc, iface)) = native_value(this, ctx)
            && iface.is_a(I::Document)
            && let Some(api) = frame_api(this, doc, ctx)?
        {
            let list = api.get(js_string!("childNodes"), ctx)?;
            if name != "childNodes" {
                let list = list.as_object().ok_or_else(illegal_invocation)?;
                let index = if name == "firstChild" {
                    0
                } else {
                    list.get(js_string!("length"), ctx)?
                        .to_u32(ctx)?
                        .saturating_sub(1)
                };
                let value = list.get(index, ctx)?;
                return Ok(if value.is_undefined() {
                    JsValue::null()
                } else {
                    value
                });
            }
            return Ok(list);
        }
        let Some(id) = attr(this) else {
            return original(this, args, ctx);
        };
        match name {
            "baseURI" => ret(
                with_cx(ctx, |cx| {
                    let Some(doc) = <Web as web::AttrImpl>::owner_document(cx, id)? else {
                        return Ok("about:blank".to_string());
                    };
                    <Web as web::NodeImpl>::base_uri(cx, doc)
                }),
                ctx,
            ),
            "isConnected" => Ok(false.into()),
            "childNodes" => {
                if let Some(list) = cached(this, name, ctx) {
                    return Ok(list);
                }
                let list =
                    catpaw_web::static_node_list(&runtime(ctx).page, Vec::new()).into_js(ctx)?;
                cache(this, name, &list, ctx);
                Ok(list)
            }
            _ => Ok(JsValue::null()),
        }
    });
    holder.insert_property(
        JsString::from(name),
        PropertyDescriptor::builder()
            .get(function(ctx, get, &format!("get {name}"), 0, false))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
    true
}

fn range_operation(ctx: &Context, holder: &JsObject, op: &OpDef) -> bool {
    let name = op.name;
    if !matches!(
        name,
        "setStart"
            | "setEnd"
            | "selectNodeContents"
            | "setStartBefore"
            | "setEndBefore"
            | "setStartAfter"
            | "setEndAfter"
            | "selectNode"
            | "comparePoint"
            | "isPointInRange"
            | "intersectsNode"
            | "insertNode"
            | "surroundContents"
    ) {
        return false;
    }
    let original = op.func;
    let call = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let first = arg(args, 0);
        if let Some(doc) = returned_document(first, ctx) {
            let mut values = args.to_vec();
            values[0] = doc;
            return original(this, &values, ctx);
        }
        let Some(id) = attr(first) else {
            return original(this, args, ctx);
        };
        this_object(this, I::Range, ctx)?;
        if matches!(name, "insertNode" | "surroundContents") {
            return Err(exception_to_js(
                Exception::hierarchy_request("An attribute cannot be inserted."),
                ctx,
            ));
        }
        const ROOT: &str = "[[RangeRoot]]";
        let root = if let Some(node) = cached(first, ROOT, ctx) {
            node
        } else {
            let point = with_cx(ctx, |cx| {
                let doc = <Web as web::AttrImpl>::owner_document(cx, id)?
                    .unwrap_or_else(|| cx.page.document());
                Ok(Web::attribute_range_root(cx, doc))
            })
            .map_err(|e| exception_to_js(e, ctx))?;
            // The private receiver is used only for argument conversion.
            // All public getters, including those on clones, return Attr.
            let node: JsValue = JsObject::from_proto_and_data(
                None,
                NodeWrapper {
                    id: point,
                    iface: I::Node,
                },
            )
            .into();
            runtime(ctx).nodes.borrow_mut().insert(
                point,
                NodeSlot {
                    wrapper: first.as_object().unwrap(),
                    cache: Vec::new(),
                },
            );
            cache(first, ROOT, &node, ctx);
            node
        };
        let mut values = args.to_vec();
        values[0] = root;
        original(this, &values, ctx)
    });
    holder.insert_property(
        JsString::from(name),
        method_descriptor(function(ctx, call, name, op.length, false)),
    );
    true
}

pub(super) fn operation(ctx: &Context, holder: &JsObject, iface: I, op: &OpDef) -> bool {
    if iface == I::Document && op.name == "createElementNS" {
        return svg_values::install_creation(ctx, holder, op);
    }
    if iface == I::Range {
        return range_operation(ctx, holder, op);
    }
    let name = op.name;
    if iface == I::Document && name == "createRange" {
        frame_document::install(ctx, holder);
    }
    if !matches!(
        (iface, name),
        (I::Document, "importNode" | "createRange")
            | (
                I::Node,
                "cloneNode"
                    | "compareDocumentPosition"
                    | "getRootNode"
                    | "hasChildNodes"
                    | "normalize"
                    | "contains"
                    | "isSameNode"
                    | "isEqualNode"
                    | "lookupPrefix"
                    | "lookupNamespaceURI"
                    | "isDefaultNamespace"
            )
    ) {
        return false;
    }
    let original = op.func;
    let call = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let first = arg(args, 0);
        if matches!(
            name,
            "compareDocumentPosition" | "contains" | "isSameNode" | "isEqualNode"
        ) && let Some(doc) = returned_document(first, ctx)
        {
            return original(this, &[doc], ctx);
        }
        if name == "contains"
            && first.is_object()
            && let Some(Native::Node(doc, kind)) = native_value(this, ctx)
            && kind.is_a(I::Document)
            && native_value(first, ctx).is_none()
            && let Some(api) = frame_api(this, doc, ctx)?
        {
            let method = api
                .get(js_string!("compareDocumentPosition"), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?;
            let position = method.call(&api.into(), &args[..1], ctx)?.to_u32(ctx)?;
            return Ok((position & 16 != 0).into());
        }
        if name == "compareDocumentPosition" {
            if let Some(Native::Node(doc, kind)) = native_value(this, ctx)
                && kind.is_a(I::Document)
                && native_value(first, ctx).is_none()
                && let Some(api) = frame_api(this, doc, ctx)?
            {
                require_args(args, 1, name)?;
                let method = api
                    .get(JsString::from(name), ctx)?
                    .as_callable()
                    .ok_or_else(illegal_invocation)?;
                return method.call(&api.into(), &args[..1], ctx);
            }
            return original(this, args, ctx);
        }
        if name == "createRange" {
            let doc = this_node(this, I::Document, ctx)?;
            if let Some(api) = frame_api(this, doc, ctx)? {
                let method = api
                    .get(JsString::from(name), ctx)?
                    .as_callable()
                    .ok_or_else(illegal_invocation)?;
                return method.call(&api.into(), &[], ctx);
            }
            return original(this, args, ctx);
        }
        if name == "importNode" {
            let Some(id) = attr(first) else {
                return original(this, args, ctx);
            };
            let doc = this_node(this, I::Document, ctx)?;
            if let Some(options) = args.get(1).filter(|v| !v.is_undefined()) {
                web::BooleanOrImportNodeOptions::from_js(options, ctx)?;
            }
            return ret(
                with_cx(ctx, |cx| catpaw_web::clone_attribute(cx, id, Some(doc))),
                ctx,
            );
        }
        let Some(id) = attr(this) else {
            if matches!(name, "contains" | "isSameNode" | "isEqualNode")
                && let Some(value) = peer::compare_node(ctx, this, first, name)?
            {
                return Ok(value.into());
            }
            if name == "isEqualNode"
                && let Some(equal) = frame_document::equal_documents(ctx, this, first)?
            {
                return Ok(equal.into());
            }
            if matches!(name, "contains" | "isSameNode" | "isEqualNode") && attr(first).is_some() {
                this_node(this, I::Node, ctx)?;
                return Ok(false.into());
            }
            return original(this, args, ctx);
        };
        match name {
            "cloneNode" => ret(
                with_cx(ctx, |cx| catpaw_web::clone_attribute(cx, id, None)),
                ctx,
            ),
            "hasChildNodes" => Ok(false.into()),
            "normalize" => Ok(JsValue::undefined()),
            "getRootNode" => {
                web::GetRootNodeOptions::from_js(first, ctx)?;
                Ok(this.clone())
            }
            "contains" | "isSameNode" | "isEqualNode" => {
                require_args(args, 1, name)?;
                let Some(other) = attr(first) else {
                    if !first.is_null_or_undefined() {
                        node_from_js(first, I::Node, ctx)?;
                    }
                    return Ok(false.into());
                };
                if name == "isEqualNode" {
                    ret(
                        with_cx(ctx, |cx| catpaw_web::equal_attributes(cx, id, other)),
                        ctx,
                    )
                } else {
                    Ok((id == other).into())
                }
            }
            _ => {
                require_args(args, 1, name)?;
                let text = if first.is_null_or_undefined() {
                    None
                } else {
                    Some(string_from_js(first, ctx)?)
                };
                if name == "isDefaultNamespace" {
                    return ret(
                        with_cx(ctx, |cx| {
                            let Some(node) = <Web as web::AttrImpl>::owner_element(cx, id)? else {
                                return Ok(text.as_deref().is_none_or(str::is_empty));
                            };
                            <Web as web::NodeImpl>::is_default_namespace(cx, node, text)
                        }),
                        ctx,
                    );
                }
                ret(
                    with_cx(ctx, |cx| {
                        let Some(node) = <Web as web::AttrImpl>::owner_element(cx, id)? else {
                            return Ok(None);
                        };
                        if name == "lookupPrefix" {
                            <Web as web::NodeImpl>::lookup_prefix(cx, node, text)
                        } else {
                            <Web as web::NodeImpl>::lookup_namespace_uri(cx, node, text)
                        }
                    }),
                    ctx,
                )
            }
        }
    });
    holder.insert_property(
        JsString::from(name),
        method_descriptor(function(ctx, call, name, op.length, false)),
    );
    true
}
