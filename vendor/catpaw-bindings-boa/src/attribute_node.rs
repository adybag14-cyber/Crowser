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
        ) && let Some(Native::Node(id, _)) = this.with_object(direct_native).flatten()
        {
            return fast_node_link(id, name, ctx);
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

pub(super) fn operation(ctx: &Context, holder: &JsObject, iface: I, op: &OpDef) -> bool {
    let name = op.name;
    if !matches!(
        (iface, name),
        (I::Document, "importNode")
            | (
                I::Node,
                "cloneNode"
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
