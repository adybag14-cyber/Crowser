//! Trusted Types. Store the value and the policy callbacks in native
//! objects so changing a JS prototype cannot create a trusted value.
use super::*;
use catpaw_web::csp;

pub const NAMES: &[&str] = &[
    "TrustedTypePolicy",
    "TrustedTypePolicyFactory",
    "TrustedHTML",
    "TrustedScript",
    "TrustedScriptURL",
];
const DEFAULT: &str = "defaultTrustedTypePolicy";
const CACHE: &str = "trustedTypesBindings";
const HTML: &str = "http://www.w3.org/1999/xhtml";
const SVG: &str = "http://www.w3.org/2000/svg";
const MATH: &str = "http://www.w3.org/1998/Math/MathML";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const KINDS: [&str; 3] = ["TrustedHTML", "TrustedScript", "TrustedScriptURL"];

#[derive(Trace, Finalize, JsData)]
struct Token {
    kind: u8,
    value: JsString,
}
#[derive(Trace, Finalize, JsData)]
struct Policy {
    name: JsString,
    callbacks: [Option<JsObject>; 4],
}

pub(super) fn get(ctx: &mut Context, name: &str) -> JsResult<JsValue> {
    let rt = runtime(ctx);
    let saved = rt.builtins.borrow().get(CACHE).and_then(JsValue::as_object);
    let api = if let Some(api) = saved {
        api
    } else {
        let host = function(
            ctx,
            NativeFunction::from_fn_ptr(dispatch),
            "trustedTypes",
            0,
            false,
        );
        let api = extension_call(
            ctx,
            include_str!("extensions/trusted-types.js"),
            &[host.into()],
        )?
        .as_object()
        .ok_or_else(illegal_invocation)?;
        rt.builtins.borrow_mut().insert(CACHE, api.clone().into());
        api
    };
    api.get(JsString::from(name), ctx)
}

pub(crate) fn token(v: &JsValue, kind: u8) -> Option<JsString> {
    let obj = v.as_object()?;
    let t = obj.downcast_ref::<Token>()?;
    (t.kind == kind).then(|| t.value.clone())
}

fn valid_policy(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Policy>())
        .ok_or_else(illegal_invocation)
}

fn create_callback(policy: &JsObject, kind: u8) -> Option<JsObject> {
    policy
        .downcast_ref::<Policy>()?
        .callbacks
        .get(usize::from(kind))?
        .clone()
}

pub(super) fn parser_callback(ctx: &Context) -> Option<JsObject> {
    let rt = runtime(ctx);
    if !csp::trusted_sinks(&rt.page) {
        return None;
    }
    let policy = rt
        .builtins
        .borrow()
        .get(DEFAULT)
        .and_then(JsValue::as_object)?;
    create_callback(&policy, 3)
}

pub(super) fn event_attribute(name: &str) -> bool {
    name.starts_with("on")
        && (crate::generated::INTERFACES.iter().any(|def| {
            matches!(
                def.id,
                I::HTMLElement | I::Window | I::SVGElement | I::HTMLBodyElement
            ) && def.attrs.iter().any(|a| a.name == name)
        }) || matches!(
            name,
            // Event handler content attributes are sinks on any HTML,
            // SVG or MathML element, including handlers defined by other
            // specifications and absent from the generated HTML IDL.
            "onanimationstart"
                | "onanimationiteration"
                | "onanimationend"
                | "onanimationcancel"
                | "ontransitionrun"
                | "ontransitionstart"
                | "ontransitionend"
                | "ontransitioncancel"
                | "onbegin"
                | "onend"
                | "onrepeat"
                | "onencrypted"
                | "onwaitingforkey"
                | "onbeforematch"
                | "onbeforetoggle"
                | "ontoggle"
                | "oncontextlost"
                | "oncontextrestored"
                | "onbeforeinput"
                | "onformdata"
                | "onsecuritypolicyviolation"
                | "onpointerrawupdate"
                | "onbeforexrselect"
                | "onscrollend"
                | "oncontentvisibilityautostatechange"
                | "oncommand"
                | "onbeforeunload"
                | "onpageswap"
                | "onpagereveal"
                | "onpopstate"
                | "onhashchange"
                | "onrejectionhandled"
                | "onunhandledrejection"
        ))
}

/// Return both the required interface and the sink name passed to the
/// default policy. Only attribute names are ASCII case insensitive.
fn required_type<'a>(
    tag: &str,
    name: &'a str,
    ns: &str,
    attr_ns: &str,
    property: bool,
) -> Option<(u8, &'a str)> {
    let ns = if ns.is_empty() { HTML } else { ns };
    let html = ns == HTML;
    let script = tag.eq_ignore_ascii_case("script");
    let iframe = tag.eq_ignore_ascii_case("iframe");
    if property {
        return match name {
            "innerHTML" => Some((0, "Element innerHTML")),
            "outerHTML" => Some((0, "Element outerHTML")),
            "srcdoc" if html && iframe => Some((0, "HTMLIFrameElement srcdoc")),
            "src" if html && script => Some((2, "HTMLScriptElement src")),
            "text" if html && script => Some((1, "HTMLScriptElement text")),
            "textContent" if html && script => Some((1, "HTMLScriptElement textContent")),
            "innerText" if html && script => Some((1, "HTMLScriptElement innerText")),
            _ => None,
        };
    }
    if script && ns == SVG && matches!(attr_ns, "" | XLINK) && name.eq_ignore_ascii_case("href") {
        return Some((2, "SVGScriptElement href"));
    }
    if !attr_ns.is_empty() {
        return None;
    }
    if html && script && name.eq_ignore_ascii_case("src") {
        return Some((2, "HTMLScriptElement src"));
    }
    if html && iframe && name.eq_ignore_ascii_case("srcdoc") {
        return Some((0, "HTMLIFrameElement srcdoc"));
    }
    if matches!(ns, HTML | SVG | MATH)
        && name
            .as_bytes()
            .get(..2)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"on"))
        && event_attribute(&name.to_ascii_lowercase())
    {
        return Some((1, name));
    }
    None
}

fn dispatch(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let op = string_from_js(arg(args, 0), ctx)?;
    let first = arg(args, 1);
    match op.as_str() {
        // Attr setters have DOMString (or nullable DOMString) IDL, not
        // TrustedType unions. Perform the string conversion before looking
        // up the owner, since toString itself can detach the attribute.
        "attributeValue" | "attachAttribute" => {
            use catpaw_web::{Web, generated::AttrImpl};
            let attach = op == "attachAttribute";
            let attr = object_from_js(first, I::Attr, ctx)?;
            let input = arg(args, 2);
            let text = if attach {
                ret(with_cx(ctx, |cx| Web::value(cx, attr)), ctx)?
            } else if arg(args, 3).to_boolean() && input.is_null_or_undefined() {
                JsString::default().into()
            } else {
                input.to_string(ctx)?.into()
            };
            let owner = if attach {
                Some(node_from_js(input, I::Element, ctx)?)
            } else {
                with_cx(ctx, |cx| Web::owner_element(cx, attr))
                    .map_err(|e| exception_to_js(e, ctx))?
            };
            let Some(owner) = owner else { return Ok(text) };
            let (name, ns) = with_cx(ctx, |cx| {
                Ok((Web::local_name(cx, attr)?, Web::namespace_uri(cx, attr)?))
            })
            .map_err(|e| exception_to_js(e, ctx))?;
            let converted = attribute(owner, &name, ns.as_deref(), &text, ctx)?;
            if attach {
                // Conversion can run arbitrary script. Recheck ownership
                // before writing, and let DOM handle InUseAttributeError
                // and replacement using the *current* attribute list.
                with_cx(ctx, |cx| {
                    if Web::owner_element(cx, attr)?.is_none_or(|el| el == owner)
                        && Web::value(cx, attr)? != converted
                    {
                        Web::set_value(cx, attr, converted)?;
                    }
                    Ok(())
                })
                .map_err(|e| exception_to_js(e, ctx))?;
                Ok(JsValue::undefined())
            } else {
                Ok(JsString::from(converted.as_str()).into())
            }
        }
        "parserOptions" => {
            let policy = valid_policy(first)?;
            let callback = create_callback(&policy, 3)
                .ok_or_else(|| type_error("Policy has no createParserOptions callback"))?;
            let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
            let options = sanitizer::vet_options(&callback, arg(args, 3), &args[4..], ctx)?;
            Ok(JsObject::from_proto_and_data(Some(proto), options).into())
        }
        "policy" => {
            let name = first.to_string(ctx)?;
            let proto = arg(args, 2).as_object().ok_or_else(illegal_invocation)?;
            let mut callbacks = [None, None, None, None];
            for (i, slot) in callbacks.iter_mut().enumerate() {
                let callback = arg(args, i + 3);
                if !callback.is_undefined() {
                    *slot = Some(
                        callback
                            .as_callable()
                            .ok_or_else(|| type_error("Expected a policy callback"))?,
                    );
                }
            }
            let rt = runtime(ctx);
            let name_text = name.to_std_string_lossy();
            if !csp::register_trusted_policy(&rt.page, &name_text) {
                return Err(type_error("Trusted Types policy is not permitted"));
            }
            let policy = JsObject::from_proto_and_data(Some(proto), Policy { name, callbacks });
            if name_text == "default" {
                rt.builtins
                    .borrow_mut()
                    .insert(DEFAULT, policy.clone().into());
            }
            Ok(policy.into())
        }
        "name" => {
            let obj = valid_policy(first)?;
            let name = obj
                .downcast_ref::<Policy>()
                .ok_or_else(illegal_invocation)?
                .name
                .clone();
            Ok(name.into())
        }
        "default" => Ok(runtime(ctx)
            .builtins
            .borrow()
            .get(DEFAULT)
            .cloned()
            .unwrap_or_else(JsValue::null)),
        "getAttributeType" | "getPropertyType" => {
            let tag = string_from_js(first, ctx)?;
            let name = string_from_js(arg(args, 2), ctx)?;
            let ns = if arg(args, 3).is_null_or_undefined() {
                String::new()
            } else {
                string_from_js(arg(args, 3), ctx)?
            };
            let attr = if arg(args, 4).is_null_or_undefined() {
                String::new()
            } else {
                string_from_js(arg(args, 4), ctx)?
            };
            Ok(
                required_type(&tag, &name, &ns, &attr, op == "getPropertyType")
                    .map_or_else(JsValue::null, |(kind, _)| {
                        JsString::from(KINDS[kind as usize]).into()
                    }),
            )
        }
        "create" | "empty" => {
            let kind = arg(args, 2).to_u32(ctx)? as u8;
            let proto = arg(args, 3).as_object().ok_or_else(illegal_invocation)?;
            let value = if op == "empty" {
                JsString::default()
            } else {
                let policy = valid_policy(first)?;
                let input = arg(args, 4).to_string(ctx)?;
                let callback = create_callback(&policy, kind)
                    .ok_or_else(|| type_error("Policy has no callback for this type"))?;
                let mut values = vec![input.into()];
                if args.len() > 5 {
                    values.extend_from_slice(&args[5..]);
                }
                let result = callback.call(&JsValue::undefined(), &values, ctx)?;
                if result.is_null_or_undefined() {
                    JsString::default()
                } else {
                    result.to_string(ctx)?
                }
            };
            Ok(JsObject::from_proto_and_data(Some(proto), Token { kind, value }).into())
        }
        "is" | "read" => {
            let kind = arg(args, 2).to_u32(ctx)? as u8;
            let data = token(first, kind);
            if op == "is" {
                return Ok(data.is_some().into());
            }
            Ok(data.ok_or_else(illegal_invocation)?.into())
        }
        _ => Err(illegal_invocation()),
    }
}

/// Dynamic compilation cannot substitute modified source. Enforce the
/// default policy's decision before entering the ordinary CSP hook.
pub(crate) fn dynamic(
    prefix: Option<&str>,
    parameters: &[JsString],
    body: &JsString,
    ctx: &mut Context,
) -> JsResult<()> {
    let (label, source) = if let Some(prefix) = prefix {
        let mut code: Vec<u16> = format!("{prefix} anonymous(").encode_utf16().collect();
        for (i, param) in parameters.iter().enumerate() {
            if i != 0 {
                code.push(44)
            }
            code.extend(param.iter());
        }
        code.extend("\n) {\n".encode_utf16());
        code.extend(body.iter());
        code.extend("\n}".encode_utf16());
        ("Function", JsString::from(code.as_slice()))
    } else {
        ("eval", body.clone())
    };
    let rt = runtime(ctx);
    let default = rt
        .builtins
        .borrow()
        .get(DEFAULT)
        .and_then(JsValue::as_object);
    if let Some(policy) = default
        && let Some(callback) = create_callback(&policy, 1)
    {
        let value = callback.call(
            &JsValue::undefined(),
            &[
                source.clone().into(),
                js_string!("TrustedScript").into(),
                JsString::from(label).into(),
            ],
            ctx,
        )?;
        if !value.is_null_or_undefined() && value.to_string(ctx)? == source {
            return Ok(());
        }
    }
    if !csp::report_untrusted_input(&rt.page, label, &source.to_std_string_lossy()) {
        return Err(JsNativeError::eval()
            .with_message("This document requires TrustedScript for dynamic compilation")
            .into());
    }
    Ok(())
}

fn convert(text: String, kind: u8, sink: &str, ctx: &mut Context) -> JsResult<String> {
    let rt = runtime(ctx);
    if !csp::trusted_sinks(&rt.page) {
        return Ok(text);
    }
    let default = rt
        .builtins
        .borrow()
        .get(DEFAULT)
        .and_then(JsValue::as_object);
    if let Some(policy) = default
        && let Some(cb) = create_callback(&policy, kind)
    {
        let value = cb.call(
            &JsValue::undefined(),
            &[
                JsString::from(text.as_str()).into(),
                JsString::from(KINDS[kind as usize]).into(),
                JsString::from(sink).into(),
            ],
            ctx,
        )?;
        if !value.is_null_or_undefined() {
            return string_from_js(&value, ctx);
        }
    }
    if csp::report_untrusted_input(&rt.page, sink, &text) {
        Ok(text)
    } else {
        Err(type_error("A Trusted Type is required for this operation"))
    }
}

pub fn sink(
    value: &JsValue,
    kind: u8,
    sink: &str,
    null_empty: bool,
    ctx: &mut Context,
) -> JsResult<String> {
    if let Some(data) = token(value, kind) {
        return Ok(data.to_std_string_lossy());
    }
    let text = if null_empty && value.is_null() {
        String::new()
    } else {
        string_from_js(value, ctx)?
    };
    convert(text, kind, sink, ctx)
}

pub fn attribute(
    id: NodeId,
    name: &str,
    namespace: Option<&str>,
    value: &JsValue,
    ctx: &mut Context,
) -> JsResult<String> {
    // Keep ordinary DOM attributes on the existing conversion path.
    if namespace.unwrap_or_default().is_empty() && (name == "nonce" || name == "type") {
        let converted = string_from_js(value, ctx)?;
        let page = &runtime(ctx).page;
        if name == "nonce" {
            csp::nonce_attribute_set(page, id);
        } else {
            catpaw_web::canvas::queue_source_update(page, id, name);
        }
        return Ok(converted);
    }
    let name = name.rsplit(':').next().unwrap_or(name);
    if !name.eq_ignore_ascii_case("src")
        && !name.eq_ignore_ascii_case("href")
        && !name.eq_ignore_ascii_case("srcdoc")
        && !name
            .as_bytes()
            .get(..2)
            .is_some_and(|x| x.eq_ignore_ascii_case(b"on"))
    {
        return string_from_js(value, ctx);
    }
    let target = {
        let rt = runtime(ctx);
        let dom = rt.page.dom.borrow();
        dom.element(id).and_then(|el| {
            required_type(
                el.local_name().as_ref(),
                name,
                el.namespace().as_ref(),
                namespace.unwrap_or(""),
                false,
            )
        })
    };
    if let Some((kind, label)) = target {
        if label == name {
            return sink(
                value,
                kind,
                &format!("Element {}", name.to_ascii_lowercase()),
                false,
                ctx,
            );
        }
        return sink(value, kind, label, false, ctx);
    }
    let converted = string_from_js(value, ctx)?;
    if matches!(name, "src" | "href") && matches!(namespace.unwrap_or_default(), "" | XLINK) {
        catpaw_web::canvas::queue_source_update(&runtime(ctx).page, id, name);
    }
    Ok(converted)
}

pub fn text_content(
    id: NodeId,
    value: &JsValue,
    inner: bool,
    ctx: &mut Context,
) -> JsResult<String> {
    let label = {
        let rt = runtime(ctx);
        let dom = rt.page.dom.borrow();
        dom.element(id).and_then(|e| {
            required_type(
                e.local_name().as_ref(),
                if inner { "innerText" } else { "textContent" },
                e.namespace().as_ref(),
                "",
                true,
            )
        })
    };
    if let Some((kind, name)) = label {
        return sink(value, kind, name, true, ctx);
    }
    string_from_js_null_empty(value, ctx)
}

pub fn write(args: &[JsValue], name: &str, ctx: &mut Context) -> JsResult<Vec<String>> {
    let mut all = true;
    let mut text = String::new();
    for v in args {
        if let Some(data) = token(v, 0) {
            text.push_str(&data.to_std_string_lossy());
        } else {
            all = false;
            text.push_str(&string_from_js(v, ctx)?);
        }
    }
    if !all {
        text = convert(text, 0, name, ctx)?
    }
    Ok(vec![text])
}
