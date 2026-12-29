//! Bind the typed CSS wrappers lazily. They operate on the same CSSOM as
//! element.style and getComputedStyle. Caches belong to a single Boa realm.
use super::*;

const TRANSFORMS: &[&str] = &[
    "CSSTransformValue",
    "CSSTransformComponent",
    "CSSTranslate",
    "CSSScale",
    "CSSRotate",
    "CSSSkew",
    "CSSSkewX",
    "CSSSkewY",
    "CSSPerspective",
    "CSSMatrixComponent",
    "CSSPositionValue",
];
const GEOMETRY: &[&str] = &[
    "DOMMatrix",
    "WebKitCSSMatrix",
    "DOMMatrixReadOnly",
    "DOMPoint",
    "DOMPointReadOnly",
    "DOMQuad",
];

fn module(ctx: &mut Context, index: usize) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    if let Some(api) = rt.typed.borrow()[index].clone() {
        return Ok(api);
    }
    let value = match index {
        1 => extension_call(
            ctx,
            include_str!("extensions/geometry.js"),
            &[matches!(rt.realm.get(), Realm::Worker).into()],
        )?,
        2 => {
            let core = module(ctx, 0)?;
            extension_call(
                ctx,
                include_str!("extensions/transforms.js"),
                &[core.into()],
            )?
        }
        3 => ctx.eval(boa_engine::Source::from_bytes(include_str!(
            "extensions/elements.js"
        )))?,
        _ => {
            // CSS Typed OM requests the computed value. getComputedStyle
            // exposes used dimensions in pixels for laid-out boxes.
            let raw = NativeFunction::from_copy_closure(|_, args, ctx| {
                let element = node_from_js(arg(args, 0), I::Element, ctx)?;
                let key = string_from_js(arg(args, 1), ctx)?;
                let value = catpaw_web::computed_property(&runtime(ctx).page, element, None, &key);
                Ok(JsString::from(value.as_str()).into())
            });
            let raw = function(ctx, raw, "computedProperty", 2, false);
            extension_call(ctx, include_str!("extensions/typed.js"), &[raw.into()])?
        }
    };
    let api = value
        .as_object()
        .ok_or_else(|| type_error("Missing CSS or geometry module"))?;
    rt.typed.borrow_mut()[index] = Some(api.clone());
    Ok(api)
}

pub(super) fn member(ctx: &mut Context, key: &str) -> JsResult<JsValue> {
    let index = if GEOMETRY.contains(&key) {
        1
    } else if TRANSFORMS.contains(&key) {
        2
    } else {
        0
    };
    let key = if key == "WebKitCSSMatrix" {
        "DOMMatrix"
    } else {
        key
    };
    module(ctx, index)?.get(JsString::from(key), ctx)
}

pub(super) fn globals(ctx: &mut Context, realm: Realm) {
    let global = ctx.global_object();
    for name in [
        "CSSStyleValue",
        "CSSImageValue",
        "CSSColorValue",
        "CSSRGB",
        "CSSHSL",
        "CSSHWB",
        "CSSKeywordValue",
        "CSSNumericValue",
        "CSSUnitValue",
        "CSSMathValue",
        "CSSMathSum",
        "CSSMathNegate",
        "CSSMathProduct",
        "CSSMathInvert",
        "CSSMathMin",
        "CSSMathMax",
        "CSSMathClamp",
        "CSSNumericArray",
        "CSSUnparsedValue",
        "CSSVariableReferenceValue",
        "StylePropertyMap",
        "StylePropertyMapReadOnly",
    ]
    .into_iter()
    .chain(GEOMETRY.iter().copied())
    .chain(TRANSFORMS.iter().copied())
    {
        if (matches!(realm, Realm::Worker)
            && (name.starts_with("StylePropertyMap") || name == "WebKitCSSMatrix"))
            || global
                .has_own_property(JsString::from(name), ctx)
                .unwrap_or(true)
        {
            continue;
        }
        let get =
            NativeFunction::from_copy_closure(move |_, _, ctx| member(ctx, name)).deferred_global();
        let set = NativeFunction::from_copy_closure(move |this, args, ctx| {
            let receiver = this.as_object().unwrap_or_else(|| ctx.global_object());
            receiver.define_property_or_throw(
                JsString::from(name),
                hidden_descriptor(arg(args, 0).clone()),
                ctx,
            )?;
            Ok(JsValue::undefined())
        });
        lazy_property(ctx, &global, JsString::from(name), get, set);
    }
}

pub(super) fn geometry_codec(ctx: &mut Context) -> JsValue {
    let helper = NativeFunction::from_copy_closure(|_, args, ctx| {
        let input = arg(args, 0);
        if let Ok(rect) = object_from_js(input, I::DOMRectReadOnly, ctx) {
            let values = runtime(ctx)
                .page
                .with::<catpaw_web::element::RectObject, _>(rect, |r| [r.x, r.y, r.width, r.height])
                .map_err(|err| exception_to_js(err, ctx))?;
            return Ok(JsArray::from_iter(values.into_iter().map(JsValue::from), ctx).into());
        }
        let capture = module(ctx, 1)?
            .get(js_string!("snapshot"), ctx)?
            .as_callable()
            .ok_or_else(illegal_invocation)?;
        capture.call(&JsValue::undefined(), std::slice::from_ref(input), ctx)
    });
    helper.to_js_function(ctx.realm()).into()
}

pub(super) fn factories(ctx: &Context, css: &JsObject) {
    for unit in [
        "number", "percent", "px", "cm", "mm", "Q", "in", "pt", "pc", "em", "ex", "cap", "ch",
        "ic", "lh", "rem", "rex", "rcap", "rch", "ric", "rlh", "vw", "vh", "vi", "vb", "vmin",
        "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin",
        "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax", "cqw", "cqh", "cqi", "cqb", "cqmin",
        "cqmax", "deg", "grad", "rad", "turn", "s", "ms", "Hz", "kHz", "dpi", "dpcm", "dppx", "fr",
    ] {
        let f = NativeFunction::from_copy_closure(move |_, args, ctx| {
            let c = member(ctx, "CSSUnitValue")?
                .as_object()
                .ok_or_else(|| type_error("Missing CSSUnitValue"))?;
            Ok(c.construct(
                &[arg(args, 0).clone(), JsString::from(unit).into()],
                None,
                ctx,
            )?
            .into())
        });
        css.insert_property(
            JsString::from(unit),
            method_descriptor(function(ctx, f, unit, 1, false)),
        );
    }
}

fn dom_function(ctx: &Context, key: &'static str, name: &'static str, length: usize) -> JsObject {
    let native = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let method = module(ctx, 3)?.get(JsString::from(key), ctx)?;
        method
            .as_callable()
            .ok_or_else(|| type_error("Missing element operation"))?
            .call(this, args, ctx)
    });
    function(ctx, native, name, length, false)
}

pub(super) fn editing(ctx: &Context, proto: &JsObject) {
    proto.insert_property(
        js_string!("contentEditable"),
        PropertyDescriptor::builder()
            .get(dom_function(ctx, "editable", "get contentEditable", 0))
            .set(dom_function(ctx, "setEditable", "set contentEditable", 1))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
    proto.insert_property(
        js_string!("isContentEditable"),
        PropertyDescriptor::builder()
            .get(dom_function(ctx, "isEditable", "get isContentEditable", 0))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
}

pub(super) fn element(ctx: &Context, proto: &JsObject) {
    let inline = NativeFunction::from_copy_closure(|this, _, ctx| {
        let f = member(ctx, "inline")?;
        f.as_callable()
            .ok_or_else(|| type_error("Missing style map"))?
            .call(this, &[], ctx)
    });
    proto.insert_property(
        js_string!("attributeStyleMap"),
        PropertyDescriptor::builder()
            .get(function(ctx, inline, "get attributeStyleMap", 0, false))
            .enumerable(true)
            .configurable(true)
            .build(),
    );
    let computed = NativeFunction::from_copy_closure(|this, _, ctx| {
        let f = member(ctx, "computed")?;
        f.as_callable()
            .ok_or_else(|| type_error("Missing style map"))?
            .call(this, &[], ctx)
    });
    proto.insert_property(
        js_string!("computedStyleMap"),
        method_descriptor(function(ctx, computed, "computedStyleMap", 0, false)),
    );
}
