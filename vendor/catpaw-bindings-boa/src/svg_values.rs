//! Lazy SVG value objects. Merely parsing or displaying an SVG image does
//! not load the value codecs or create any of the live attribute objects.
use super::*;

pub(super) const NAMES: &[&str] = &[
    "SVGFilterElement",
    "SVGFEBlendElement",
    "SVGFEColorMatrixElement",
    "SVGFEComponentTransferElement",
    "SVGComponentTransferFunctionElement",
    "SVGFEFuncRElement",
    "SVGFEFuncGElement",
    "SVGFEFuncBElement",
    "SVGFEFuncAElement",
    "SVGFECompositeElement",
    "SVGFEConvolveMatrixElement",
    "SVGFEDiffuseLightingElement",
    "SVGFEDistantLightElement",
    "SVGFEPointLightElement",
    "SVGFESpotLightElement",
    "SVGFEDisplacementMapElement",
    "SVGFEDropShadowElement",
    "SVGFEFloodElement",
    "SVGFEGaussianBlurElement",
    "SVGFEImageElement",
    "SVGFEMergeElement",
    "SVGFEMergeNodeElement",
    "SVGFEMorphologyElement",
    "SVGFEOffsetElement",
    "SVGFESpecularLightingElement",
    "SVGFETileElement",
    "SVGFETurbulenceElement",
    "SVGUnitTypes",
    "SVGTransform",
    "SVGTransformList",
    "SVGStringList",
    "SVGAnimatedTransformList",
    "SVGAnimatedEnumeration",
    "SVGAnimatedInteger",
    "SVGAnimatedBoolean",
    "SVGAnimationElement",
    "SVGAnimateElement",
    "SVGSetElement",
    "SVGAnimateMotionElement",
    "SVGMPathElement",
    "SVGAnimateTransformElement",
    "SVGLength",
    "SVGNumber",
    "SVGAngle",
    "SVGRect",
    "SVGPoint",
    "SVGMatrix",
    "SVGAnimatedLength",
    "SVGAnimatedRect",
    "SVGAnimatedAngle",
    "SVGAnimatedNumber",
    "SVGPreserveAspectRatio",
    "SVGAnimatedPreserveAspectRatio",
    "SVGPointList",
    "SVGLengthList",
    "SVGNumberList",
    "SVGAnimatedLengthList",
    "SVGAnimatedNumberList",
];

pub(super) fn api(ctx: &mut Context) -> JsResult<JsObject> {
    let rt = runtime(ctx);
    const KEY: &str = "[[SVGValues]]";
    if let Some(api) = rt.builtins.borrow().get(KEY).and_then(JsValue::as_object) {
        return Ok(api);
    }
    let sample = NativeFunction::from_copy_closure(|this, args, ctx| {
        let id = this_node(this, I::SVGElement, ctx)?;
        let name = arg(args, 0).to_string(ctx)?.to_std_string_escaped();
        Ok(catpaw_web::svg_motion::value(&runtime(ctx).page, id, &name)
            .map_or_else(JsValue::undefined, |s| JsString::from(s).into()))
    });
    let sample = function(ctx, sample, "sample", 1, false);
    let api = extension_call(
        ctx,
        include_str!("extensions/svg_values.js"),
        &[sample.into()],
    )?
    .as_object()
    .ok_or_else(illegal_invocation)?;
    extension_call(
        ctx,
        include_str!("extensions/svg-interfaces.js"),
        &[api.clone().into()],
    )?;
    let parse = NativeFunction::from_copy_closure(|_, args, ctx| {
        let data = string_from_js(arg(args, 0), ctx)?;
        catpaw_web::Web::svg_path_segments(&data).into_js(ctx)
    });
    let parse = function(ctx, parse, "parsePath", 1, false);
    let snapshot = NativeFunction::from_copy_closure(|_, args, ctx| {
        let nodes = args
            .iter()
            .map(|v| node_from_js(v, I::SVGElement, ctx))
            .collect::<JsResult<Vec<_>>>()?;
        catpaw_web::static_node_list(&runtime(ctx).page, nodes).into_js(ctx)
    });
    let snapshot = function(ctx, snapshot, "snapshot", 0, false);
    extension_call(
        ctx,
        include_str!("extensions/svg-geometry.js"),
        &[api.clone().into(), parse.into(), snapshot.into()],
    )?;
    rt.builtins.borrow_mut().insert(KEY, api.clone().into());
    Ok(api)
}

pub(super) fn install(ctx: &Context, proto: &JsObject, kind: I) {
    if kind == I::SVGSVGElement {
        for name in [
            "pauseAnimations",
            "unpauseAnimations",
            "animationsPaused",
            "getCurrentTime",
            "setCurrentTime",
        ] {
            let length = usize::from(name == "setCurrentTime");
            let op = NativeFunction::from_copy_closure(move |this, args, ctx| {
                use catpaw_web::svg_motion;
                let root = this_node(this, I::SVGSVGElement, ctx)?;
                require_args(args, length, name)?;
                let page = &runtime(ctx).page;
                match name {
                    "animationsPaused" => return Ok(svg_motion::paused(page, root).into()),
                    "getCurrentTime" => return Ok(svg_motion::current(page, root).into()),
                    "setCurrentTime" => {
                        let t = arg(args, 0).to_number(ctx)?;
                        if !(t as f32).is_finite() {
                            return Err(type_error("Expected finite seconds"));
                        }
                        svg_motion::seek(page, root, Some(t), None);
                    }
                    _ => svg_motion::seek(page, root, None, Some(name == "pauseAnimations")),
                }
                Ok(JsValue::undefined())
            });
            proto.insert_property(
                JsString::from(name),
                method_descriptor(function(ctx, op, name, length, false)),
            );
        }
    }
    let members: &[&'static str] = match kind {
        I::SVGSVGElement => &[
            "x",
            "y",
            "width",
            "height",
            "viewBox",
            "preserveAspectRatio",
        ],
        I::SVGRectElement => &["x", "y", "width", "height", "rx", "ry"],
        I::SVGCircleElement => &["cx", "cy", "r"],
        I::SVGEllipseElement => &["cx", "cy", "rx", "ry"],
        I::SVGImageElement => &["x", "y", "width", "height", "preserveAspectRatio"],
        I::SVGForeignObjectElement | I::SVGUseElement => &["x", "y", "width", "height"],
        I::SVGLineElement | I::SVGLinearGradientElement => &["x1", "y1", "x2", "y2"],
        I::SVGRadialGradientElement => &["cx", "cy", "r", "fx", "fy", "fr"],
        I::SVGViewElement | I::SVGSymbolElement => &["viewBox", "preserveAspectRatio"],
        I::SVGPatternElement => &[
            "x",
            "y",
            "width",
            "height",
            "viewBox",
            "preserveAspectRatio",
        ],
        I::SVGMarkerElement => &[
            "refX",
            "refY",
            "markerWidth",
            "markerHeight",
            "orientAngle",
            "viewBox",
            "preserveAspectRatio",
        ],
        I::SVGGeometryElement => &["pathLength"],
        I::SVGStopElement => &["offset"],
        I::SVGTextContentElement => &["textLength"],
        I::SVGTextPathElement => &["startOffset"],
        I::SVGTextPositioningElement => &["x", "y", "dx", "dy", "rotate"],
        I::SVGPolylineElement | I::SVGPolygonElement => &["points", "animatedPoints"],
        _ => return,
    };
    for &name in members {
        let get = NativeFunction::from_copy_closure(move |this, _, ctx| {
            this_node(this, kind, ctx)?;
            api(ctx)?
                .get(js_string!("reflect"), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?
                .call(this, &[JsString::from(name).into()], ctx)
        });
        proto.insert_property(
            JsString::from(name),
            PropertyDescriptor::builder()
                .get(function(ctx, get, &format!("get {name}"), 0, false))
                .enumerable(true)
                .configurable(true)
                .build(),
        );
    }
    let methods: &[(&'static str, usize)] = match kind {
        I::SVGSVGElement => &[
            ("createSVGLength", 0),
            ("createSVGAngle", 0),
            ("createSVGPoint", 0),
            ("createSVGRect", 0),
            ("createSVGNumber", 0),
            ("createSVGMatrix", 0),
        ],
        I::SVGMarkerElement => &[("setOrientToAuto", 0), ("setOrientToAngle", 1)],
        _ => return,
    };
    for &(name, length) in methods {
        let op = NativeFunction::from_copy_closure(move |this, args, ctx| {
            this_node(this, kind, ctx)?;
            require_args(args, length, name)?;
            api(ctx)?
                .get(JsString::from(name), ctx)?
                .as_callable()
                .ok_or_else(illegal_invocation)?
                .call(this, args, ctx)
        });
        proto.insert_property(
            JsString::from(name),
            method_descriptor(function(ctx, op, name, length, false)),
        );
    }
}

/// The native arena uses SVGElement for elements without a generated
/// interface. Resolve their more specific binding at wrapper creation.
pub(super) fn install_creation(ctx: &Context, holder: &JsObject, op: &OpDef) -> bool {
    let original = op.func;
    let create = NativeFunction::from_copy_closure(move |this, args, ctx| {
        let value = original(this, args, ctx)?;
        if let Some(Native::Node(_, kind)) = value.with_object(direct_native).flatten()
            && kind.is_a(I::SVGElement)
        {
            let api = api(ctx)?;
            if kind == I::SVGElement {
                api.get(js_string!("specialize"), ctx)?
                    .as_callable()
                    .ok_or_else(illegal_invocation)?
                    .call(&value, &[], ctx)?;
            }
        }
        Ok(value)
    });
    holder.insert_property(
        JsString::from(op.name),
        method_descriptor(function(ctx, create, op.name, op.length, false)),
    );
    true
}
