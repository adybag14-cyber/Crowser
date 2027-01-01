(api => {
  "use strict";
  const tags = new Map(), reflected = new WeakMap(), values = new WeakMap();
  function fail() { throw new TypeError("Illegal invocation"); }
  function finite(v) { const n = Math.fround(+v); return Number.isFinite(n) ? n : fail(); }
  function slot(obj) { return values.get(obj) || fail(); }
  function make(C,state) {
    const value = Object.create(C.prototype);
    values.set(value,state);
    return value;
  }
  function type(name,base = Object) {
    const C = class extends base { constructor() { throw new TypeError("Illegal constructor"); } };
    if (base === Object) Object.setPrototypeOf(C,Function.prototype);
    Object.defineProperty(C,"name",{value:name,configurable:true});
    Object.defineProperty(C.prototype,Symbol.toStringTag,{value:name,configurable:true});
    return api[name] = C;
  }
  function members(C,object) {
    Object.defineProperties(C.prototype,Object.getOwnPropertyDescriptors(object));
  }
  function constants(C,prefix,labels) {
    labels.split(" ").forEach((label,value) => {
      for (const obj of [C,C.prototype]) if (!Object.hasOwn(obj,prefix+label))
        Object.defineProperty(obj,prefix+label,{value,enumerable:true});
    });
  }
  function reflect(C,key,create) {
    const descriptor = Object.getOwnPropertyDescriptor(C.prototype,key);
    if (descriptor) return;
    members(C,{get [key]() {
      if (!(this instanceof C)) fail();
      const map = reflected.get(this) || new Map();
      reflected.set(this,map);
      if (!map.has(key)) map.set(key,create(this));
      return map.get(key);
    }});
  }
  const enums = {
    lengthAdjust:"spacing spacingAndGlyphs", method:"align stretch", spacing:"auto exact", side:"left right",
    spreadMethod:"pad reflect repeat", gradientUnits:"userSpaceOnUse objectBoundingBox",
    patternUnits:"userSpaceOnUse objectBoundingBox", patternContentUnits:"userSpaceOnUse objectBoundingBox",
    filterUnits:"userSpaceOnUse objectBoundingBox", primitiveUnits:"userSpaceOnUse objectBoundingBox",
    markerUnits:"userSpaceOnUse strokeWidth",orientType:"auto angle auto-start-reverse",
    edgeMode:"duplicate wrap none", stitchTiles:"stitch noStitch",
    xChannelSelector:"R G B A", yChannelSelector:"R G B A",
    mode:"normal multiply screen darken lighten overlay color-dodge color-burn hard-light soft-light difference exclusion hue saturation color luminosity",
    feColorMatrix:"matrix saturate hueRotate luminanceToAlpha", feTurbulence:"fractalNoise turbulence",
    feMorphology:"erode dilate", operator:"over in out atop xor arithmetic"
  };
  function scalar(d) {
    const s = d.el.getAttribute(d.attr) ?? d.initial;
    if (d.kind === "String") return s;
    if (d.kind === "Boolean") return s === "true";
    if (d.kind === "Enumeration") return d.options.indexOf(s)+1;
    const parts = s.trim().split(/[\s,]+/);
    const value = Number(parts[d.index] ?? parts[0]);
    return d.kind === "Integer" ? value|0 : Number.isFinite(value) ? Math.fround(value) : 0;
  }
  function set(d,v) {
    if (d.kind === "Enumeration") {
      v = d.options[(v >>> 0)-1];
      if (!v) fail();
    } else if (d.kind === "Boolean") v = !!v;
    else if (d.kind === "Integer") v |= 0;
    else if (d.kind === "Number") v = finite(v);
    if (d.pair) {
      const pair = (d.el.getAttribute(d.attr) ?? d.initial).split(/[\s,]+/);
      pair[1] ??= pair[0];
      pair[d.index] = v;
      v = pair.join(" ");
    }
    d.el.setAttribute(d.attr,String(v));
  }
  const scalarMembers = {
    get baseVal() { return scalar(slot(this)); },
    set baseVal(v) { set(slot(this),v); },
    get animVal() { return scalar(slot(this)); }
  };
  for (const name of ["Boolean","Enumeration","Integer"]) members(type("SVGAnimated"+name),scalarMembers);
  // Existing SVGAnimatedString and SVGAnimatedNumber objects have native
  // or codec-backed data. Dispatch extension values through the same
  // prototype without shadowing baseVal/animVal on individual instances.
  for (const C of [SVGAnimatedString,api.SVGAnimatedNumber]) {
    const base = Object.getOwnPropertyDescriptor(C.prototype,"baseVal");
    const anim = Object.getOwnPropertyDescriptor(C.prototype,"animVal");
    members(C,{
      get baseVal() { return values.has(this) ? scalar(slot(this)) : base.get.call(this); },
      set baseVal(v) { if (values.has(this)) set(slot(this),v); else base.set.call(this,v); },
      get animVal() { return values.has(this) ? scalar(slot(this)) : anim.get.call(this); }
    });
  }
  function animated(C,key,kind) {
    reflect(C,key,el => {
      const pair = /^(kernelUnitLength|order|radius|stdDeviation|baseFrequency)[XY]$/.test(key);
      const attr = pair ? key.slice(0,-1) : key === "in1" ? "in" : key === "orientType" ? "orient" : key;
      const options = (enums[el.localName] || enums[key] || "identity table discrete linear gamma").split(" ");
      const initial = kind === "String" ? "" : kind === "Enumeration" ? options[/^(filterUnits|gradientUnits|patternUnits|markerUnits)$/.test(key) ? 1 : 0] :
        attr === "order" ? "3" : /^(slope|amplitude|exponent|divisor|surfaceScale|diffuseConstant|specularConstant|specularExponent|numOctaves)$/.test(attr) ? "1" : "0";
      const built = api.animated(el,key,kind,attr,initial);
      if (built) return built;
      const value = make(api["SVGAnimated"+kind] || SVGAnimatedString,{el,attr,kind,initial,options,pair,index:pair && key.endsWith("Y") ? 1 : 0});
      return value;
    });
  }
  function filter(name,tag,fields,options = {}) {
    const C = type(name,options.base || SVGElement);
    if (tag) tags.set(tag,C);
    for (const [prefix,labels] of Object.entries(options.constants || {})) constants(C,prefix,labels);
    for (const [kind,names] of Object.entries(fields))
      for (const key of names.split(" ")) animated(C,key,kind);
    if (options.primitive) {
      for (const key of ["x","y","width","height"]) animated(C,key,"Length");
      animated(C,"result","String");
    }
    if (options.deviation) members(C,{setStdDeviation(x,y) {
      if (!(this instanceof C)) fail();
      this.setAttribute("stdDeviation",finite(x)+" "+finite(y));
    }});
  }
  api.specialize = function() {
    const C = tags.get(this.localName);
    if (C) Object.setPrototypeOf(this,C.prototype);
  };
  // Filter Effects WebIDL. Keep the reflected attribute types grouped
  // so every primitive uses the same live value and list machinery.
  filter("SVGFilterElement","filter",{Enumeration:"filterUnits primitiveUnits", Length:"x y width height"});
  filter("SVGFEBlendElement","feBlend",{String:"in1 in2", Enumeration:"mode"}, {primitive:true, constants:{SVG_FEBLEND_MODE_:"UNKNOWN NORMAL MULTIPLY SCREEN DARKEN LIGHTEN OVERLAY COLOR_DODGE COLOR_BURN HARD_LIGHT SOFT_LIGHT DIFFERENCE EXCLUSION HUE SATURATION COLOR LUMINOSITY"}});
  filter("SVGFEColorMatrixElement","feColorMatrix",{String:"in1", Enumeration:"type", NumberList:"values"}, {primitive:true, constants:{SVG_FECOLORMATRIX_TYPE_:"UNKNOWN MATRIX SATURATE HUEROTATE LUMINANCETOALPHA"}});
  filter("SVGFEComponentTransferElement","feComponentTransfer",{String:"in1"}, {primitive:true});
  filter("SVGComponentTransferFunctionElement","",{Enumeration:"type", NumberList:"tableValues", Number:"slope intercept amplitude exponent offset"}, {constants:{SVG_FECOMPONENTTRANSFER_TYPE_:"UNKNOWN IDENTITY TABLE DISCRETE LINEAR GAMMA"}});
  filter("SVGFEFuncRElement","feFuncR",{}, {base:api.SVGComponentTransferFunctionElement});
  filter("SVGFEFuncGElement","feFuncG",{}, {base:api.SVGComponentTransferFunctionElement});
  filter("SVGFEFuncBElement","feFuncB",{}, {base:api.SVGComponentTransferFunctionElement});
  filter("SVGFEFuncAElement","feFuncA",{}, {base:api.SVGComponentTransferFunctionElement});
  filter("SVGFECompositeElement","feComposite",{String:"in1 in2", Enumeration:"operator", Number:"k1 k2 k3 k4"}, {primitive:true, constants:{SVG_FECOMPOSITE_OPERATOR_:"UNKNOWN OVER IN OUT ATOP XOR ARITHMETIC"}});
  filter("SVGFEConvolveMatrixElement","feConvolveMatrix",{String:"in1", Integer:"orderX orderY targetX targetY", NumberList:"kernelMatrix", Number:"divisor bias kernelUnitLengthX kernelUnitLengthY", Enumeration:"edgeMode", Boolean:"preserveAlpha"}, {primitive:true, constants:{SVG_EDGEMODE_:"UNKNOWN DUPLICATE WRAP NONE"}});
  filter("SVGFEDiffuseLightingElement","feDiffuseLighting",{String:"in1", Number:"surfaceScale diffuseConstant kernelUnitLengthX kernelUnitLengthY"}, {primitive:true});
  filter("SVGFEDistantLightElement","feDistantLight",{Number:"azimuth elevation"});
  filter("SVGFEPointLightElement","fePointLight",{Number:"x y z"});
  filter("SVGFESpotLightElement","feSpotLight",{Number:"x y z pointsAtX pointsAtY pointsAtZ specularExponent limitingConeAngle"});
  filter("SVGFEDisplacementMapElement","feDisplacementMap",{String:"in1 in2", Number:"scale", Enumeration:"xChannelSelector yChannelSelector"}, {primitive:true, constants:{SVG_CHANNEL_:"UNKNOWN R G B A"}});
  filter("SVGFEDropShadowElement","feDropShadow",{String:"in1", Number:"dx dy stdDeviationX stdDeviationY"}, {primitive:true, deviation:true});
  filter("SVGFEFloodElement","feFlood",{}, {primitive:true});
  filter("SVGFEGaussianBlurElement","feGaussianBlur",{String:"in1", Number:"stdDeviationX stdDeviationY", Enumeration:"edgeMode"}, {primitive:true, constants:{SVG_EDGEMODE_:"UNKNOWN DUPLICATE WRAP NONE"}, deviation:true});
  filter("SVGFEImageElement","feImage",{PreserveAspectRatio:"preserveAspectRatio", String:"crossOrigin href"}, {primitive:true});
  filter("SVGFEMergeElement","feMerge",{}, {primitive:true});
  filter("SVGFEMergeNodeElement","feMergeNode",{String:"in1"});
  filter("SVGFEMorphologyElement","feMorphology",{String:"in1", Enumeration:"operator", Number:"radiusX radiusY"}, {primitive:true, constants:{SVG_MORPHOLOGY_OPERATOR_:"UNKNOWN ERODE DILATE"}});
  filter("SVGFEOffsetElement","feOffset",{String:"in1", Number:"dx dy"}, {primitive:true});
  filter("SVGFESpecularLightingElement","feSpecularLighting",{String:"in1", Number:"surfaceScale specularConstant specularExponent kernelUnitLengthX kernelUnitLengthY"}, {primitive:true});
  filter("SVGFETileElement","feTile",{String:"in1"}, {primitive:true});
  filter("SVGFETurbulenceElement","feTurbulence",{Number:"baseFrequencyX baseFrequencyY seed", Integer:"numOctaves", Enumeration:"stitchTiles type"}, {primitive:true, constants:{SVG_TURBULENCE_TYPE_:"UNKNOWN FRACTALNOISE TURBULENCE",SVG_STITCHTYPE_:"UNKNOWN STITCH NOSTITCH"}});

  const Transform = type("SVGTransform"), Transforms = type("SVGTransformList");
  const Strings = type("SVGStringList"), AnimatedTransforms = type("SVGAnimatedTransformList");
  constants(Transform,"SVG_TRANSFORM_","UNKNOWN MATRIX TRANSLATE SCALE ROTATE SKEWX SKEWY");
  constants(type("SVGUnitTypes"),"SVG_UNIT_TYPE_","UNKNOWN USERSPACEONUSE OBJECTBOUNDINGBOX");
  function transform(matrix = {}) {
    return make(Transform,{type:1,angle:0,matrix:DOMMatrix.fromMatrix(matrix)});
  }
  function update(item,type,matrix,angle = 0) {
    const d = slot(item);
    if (d.list?.readonly) throw new DOMException("Read-only list","NoModificationAllowedError");
    Object.assign(d,{type,matrix,angle});
    if (d.list) save(d.list);
  }
  members(Transform,{
    get type() { return slot(this).type; },
    get matrix() { return slot(this).matrix; },
    get angle() { return slot(this).angle; },
    setMatrix(matrix = {}) { update(this,1,DOMMatrix.fromMatrix(matrix)); },
    setTranslate(x,y) { update(this,2,new DOMMatrix().translate(finite(x),finite(y))); },
    setScale(x,y) { update(this,3,new DOMMatrix().scale(finite(x),finite(y))); },
    setRotate(a,x,y) { a=finite(a); x=finite(x); y=finite(y); update(this,4,new DOMMatrix().translate(x,y).rotate(a).translate(-x,-y),a); },
    setSkewX(a) { a=finite(a); update(this,5,new DOMMatrix().skewX(a),a); },
    setSkewY(a) { a=finite(a); update(this,6,new DOMMatrix().skewY(a),a); }
  });
  function items(list,write = false) {
    const d = slot(list), raw = d.el.getAttribute(d.key) || "";
    if (write && d.readonly) throw new DOMException("Read-only list","NoModificationAllowedError");
    if (d.raw === raw) return d;
    if (d.transforms) {
      for (const v of d.items) slot(v).list = null;
      d.items = [];
      for (const m of raw.matchAll(/(translate|scale|rotate|skewX|skewY|matrix)\s*\(([^()]*)\)/g)) {
        const [x,y,z,...rest] = m[2].trim().split(/[\s,]+/).map(Number);
        const v = transform();
        if (m[1] === "translate") v.setTranslate(x,y ?? 0);
        else if (m[1] === "scale") v.setScale(x,y ?? x);
        else if (m[1] === "rotate") v.setRotate(x,y ?? 0,z ?? 0);
        else if (m[1] === "skewX") v.setSkewX(x);
        else if (m[1] === "skewY") v.setSkewY(x);
        else if (rest.length === 3) v.setMatrix(new DOMMatrix([x,y,z,...rest]));
        else continue;
        slot(v).list = d;
        d.items.push(v);
      }
    } else d.items = raw.split(/[\s,]+/).filter(Boolean);
    d.raw = raw;
    return d;
  }
  function save(d) {
    d.raw = d.items.map(v => {
      if (!d.transforms) return v;
      const m = v.matrix;
      return "matrix("+[m.a,m.b,m.c,m.d,m.e,m.f].join(" ")+")";
    }).join(d.key === "systemLanguage" ? "," : " ");
    d.el.setAttribute(d.key,d.raw);
  }
  function list(C,el,key,readonly) {
    const target = make(C,{el,key,readonly,transforms:C===Transforms,items:[]});
    const proxy = new Proxy(target,{get(t,p,r) {
      if (typeof p === "string" && /^(0|[1-9]\d*)$/.test(p)) return items(t).items[+p];
      return Reflect.get(t,p,r);
    }});
    values.set(proxy,slot(target));
    return proxy;
  }
  function checked(d,i) {
    if (i === undefined) fail();
    if ((i >>> 0) >= d.items.length) throw new DOMException("Invalid index","IndexSizeError");
    return i >>> 0;
  }
  function add(d,v,i,count) {
    if (v === undefined) fail();
    if (d.transforms) {
      if (!(v instanceof Transform)) fail();
      if (slot(v).list) v = transform(v.matrix);
      slot(v).list = d;
    } else v = String(v);
    const removed = d.items.splice(i,count,v);
    if (d.transforms) for (const old of removed) slot(old).list = null;
    save(d);
    return v;
  }
  for (const C of [Transforms,Strings]) members(C,{
    get length() { return items(this).items.length; },
    get numberOfItems() { return items(this).items.length; },
    clear() {
      const d = items(this,true);
      if (d.transforms) for (const old of d.items) slot(old).list = null;
      d.items = [];
      save(d);
    },
    getItem(i) { const d = items(this); return d.items[checked(d,i)]; },
    initialize(v) { const d = items(this,true); return add(d,v,0,d.items.length); },
    insertItemBefore(v,i) { if (arguments.length<2) fail(); return add(items(this,true),v,i>>>0,0); },
    replaceItem(v,i) { const d = items(this,true); return add(d,v,checked(d,i),1); },
    removeItem(i) {
      const d = items(this,true), v = d.items.splice(checked(d,i),1)[0];
      if (d.transforms) slot(v).list = null;
      save(d);
      return v;
    },
    appendItem(v) { return add(items(this,true),v,this.length,0); },
    [Symbol.iterator]() { return items(this).items.values(); }
  });
  members(Transforms,{
    createSVGTransformFromMatrix(matrix = {}) { slot(this); return transform(matrix); },
    consolidate() {
      const d = items(this,true);
      if (!d.items.length) return null;
      return this.initialize(transform(d.items.reduce((m,v)=>m.multiply(v.matrix),new DOMMatrix())));
    }
  });
  members(AnimatedTransforms,{
    get baseVal() { return slot(this).base; },
    get animVal() { return slot(this).anim; }
  });
  for (const [C,key] of [[SVGGraphicsElement,"transform"],[SVGGradientElement,"gradientTransform"],[SVGPatternElement,"patternTransform"]])
    reflect(C,key,el => make(AnimatedTransforms,{base:list(Transforms,el,key,false),anim:list(Transforms,el,key,true)}));
  members(SVGSVGElement,{
    createSVGTransform() { if (!(this instanceof SVGSVGElement)) fail(); return transform(); },
    createSVGTransformFromMatrix(matrix = {}) { if (!(this instanceof SVGSVGElement)) fail(); return transform(matrix); }
  });
  function ctm(el,screen) {
    if (!(el instanceof SVGGraphicsElement)) fail();
    let m = new DOMMatrix();
    for (let n=el; n instanceof SVGGraphicsElement; n=n.parentElement) {
      const own = Array.from(n.transform.animVal).reduce((a,t)=>a.multiply(t.matrix),new DOMMatrix());
      m = own.multiply(m);
      if (n instanceof SVGSVGElement) {
        if (!screen) break;
        const r = n.getBoundingClientRect();
        const t = n.currentTranslate;
        m = new DOMMatrix().translate(r.x+t.x,r.y+t.y).scale(n.currentScale).multiply(m);
      }
    }
    return m;
  }
  members(SVGGraphicsElement,{
    getCTM() { return ctm(this,false); },
    getScreenCTM() { return ctm(this,true); }
  });
  for (const [C,attrs] of [[SVGTextContentElement,"lengthAdjust"],[SVGTextPathElement,"method spacing side"],
    [SVGMarkerElement,"markerUnits orientType"],[SVGGradientElement,"gradientUnits spreadMethod"],
    [SVGPatternElement,"patternUnits patternContentUnits"]])
    for (const k of attrs.split(" ")) animated(C,k,"Enumeration");
  animated(SVGAElement,"target","String");
  constants(SVGTextContentElement,"LENGTHADJUST_","UNKNOWN SPACING SPACINGANDGLYPHS");
  constants(SVGTextPathElement,"TEXTPATH_METHODTYPE_","UNKNOWN ALIGN STRETCH");
  constants(SVGTextPathElement,"TEXTPATH_SPACINGTYPE_","UNKNOWN AUTO EXACT");
  constants(SVGTextPathElement,"TEXTPATH_SIDETYPE_","UNKNOWN LEFT RIGHT");
  constants(SVGMarkerElement,"SVG_MARKERUNITS_","UNKNOWN USERSPACEONUSE STROKEWIDTH");
  constants(SVGMarkerElement,"SVG_MARKER_ORIENT_","UNKNOWN AUTO ANGLE AUTO_START_REVERSE");
  constants(SVGGradientElement,"SVG_SPREADMETHOD_","UNKNOWN PAD REFLECT REPEAT");

  const Animation = type("SVGAnimationElement", SVGElement);
  for (const [key,name] of [["animate","Animate"],["set","Set"],["animateMotion","AnimateMotion"],["animateTransform","AnimateTransform"]])
    tags.set(key,type("SVG"+name+"Element",Animation));
  tags.set("mpath",type("SVGMPathElement",SVGElement));
  animated(api.SVGMPathElement,"href","String");
  for (const C of [SVGGraphicsElement,Animation]) for (const k of ["requiredExtensions","systemLanguage"])
    reflect(C,k,el=>list(Strings,el,k,false));
  function clock(el,key) {
    if (!(el instanceof Animation)) fail();
    const s = el.getAttribute(key) || (key === "begin" ? "0" : "indefinite");
    const n = parseFloat(s);
    if (!Number.isFinite(n)) throw new DOMException("Indefinite time","NotSupportedError");
    return n * (s.endsWith("ms") ? .001 : s.endsWith("min") ? 60 : s.endsWith("h") ? 3600 : 1);
  }
  members(Animation,{
    get targetElement() {
      if (!(this instanceof Animation)) fail();
      const href = this.getAttribute("href");
      return href?.startsWith("#") ? this.ownerDocument.getElementById(href.slice(1)) : this.parentElement;
    },
    getStartTime() { return clock(this,"begin"); },
    getCurrentTime() { if (!(this instanceof Animation)) fail(); return this.ownerSVGElement?.getCurrentTime() ?? 0; },
    getSimpleDuration() { return clock(this,"dur"); },
    beginElement() { this.beginElementAt(0); },
    beginElementAt(offset) { this.setAttribute("begin",(this.getCurrentTime()+finite(offset))+"s"); },
    endElement() { this.endElementAt(0); },
    endElementAt(offset) { this.setAttribute("end",(this.getCurrentTime()+finite(offset))+"s"); }
  });
  for (const key of ["begin","end","repeat"]) {
    const handlers = new WeakMap();
    members(Animation,{
      get ["on"+key]() { if (!(this instanceof Animation)) fail(); return handlers.get(this) ?? null; },
      set ["on"+key](v) {
        if (!(this instanceof Animation)) fail();
        const old = handlers.get(this);
        if (old) this.removeEventListener(key+"Event",old);
        handlers.set(this,typeof v === "function" ? v : null);
        if (handlers.get(this)) this.addEventListener(key+"Event",v);
      }
    });
  }
})
