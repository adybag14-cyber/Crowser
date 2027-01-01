// HTML Standard, HTML sanitization: configuration and modifiers.
// Filtering is performed on the detached native tree, before adoption.
(() => {
  "use strict";
  const html = "http://www.w3.org/1999/xhtml";
  const svg = "http://www.w3.org/2000/svg";
  const math = "http://www.w3.org/1998/Math/MathML";
  const states = new WeakMap();
  const words = s => s ? s.split(" ") : [];
  function vocabulary(namespace, names, attributes) {
    return [...words(names).map(name => ({name, namespace, attributes: []})),
      ...Object.entries(attributes).map(([name, attrs]) => ({name, namespace, attributes: words(attrs)}))];
  }
  const defaults = {
    comments: false, dataAttributes: false, javascriptURLs: false, processingInstructions: [],
    attributes: words("alignment-baseline baseline-shift clip-path clip-rule color color-interpolation cursor dir direction display displaystyle dominant-baseline fill fill-opacity fill-rule font-family font-size font-size-adjust font-stretch font-style font-variant font-weight lang letter-spacing marker-end marker-mid marker-start mathbackground mathcolor mathsize opacity paint-order pointer-events scriptlevel shape-rendering stop-color stop-opacity stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width text-anchor text-decoration text-overflow text-rendering title transform transform-origin unicode-bidi vector-effect visibility white-space word-spacing writing-mode"),
    elements: [
      ...vocabulary(html, "abbr address article aside b bdi bdo body br caption cite code dd dfn div dl dt em figcaption figure footer h1 h2 h3 h4 h5 h6 head header hgroup hr html i kbd main mark menu nav p pre q rp rt ruby s samp search section small span strong sub sup table tbody tfoot thead title tr u ul var wbr", {
        a:"href hreflang type", blockquote:"cite", col:"span", colgroup:"span", data:"value",
        del:"cite datetime", ins:"cite datetime", li:"value", ol:"reversed start type",
        td:"colspan headers rowspan", th:"abbr colspan headers rowspan scope", time:"datetime"
      }),
      ...vocabulary(math, "math merror mfrac mi mmultiscripts mn mphantom mprescripts mroot mrow ms msqrt mstyle msub msubsup msup mtable mtext mtr semantics", {
        a:"href hreflang type", mo:"fence form largeop lspace maxsize minsize movablelimits rspace separator stretchy symmetric",
        mover:"accent", mpadded:"depth height lspace voffset width", mspace:"depth height width",
        mtd:"columnspan rowspan", munder:"accentunder", munderover:"accent accentunder"
      }),
      ...vocabulary(svg, "defs desc g metadata title", {
        a:"href hreflang type", circle:"cx cy pathLength r", ellipse:"cx cy pathLength rx ry",
        foreignObject:"height width x y", line:"pathLength x1 x2 y1 y2",
        marker:"markerHeight markerUnits markerWidth orient preserveAspectRatio refX refY viewBox",
        path:"d pathLength", polygon:"pathLength points", polyline:"pathLength points",
        rect:"height pathLength rx ry width x y", svg:"height preserveAspectRatio viewBox width x y",
        text:"dx dy lengthAdjust rotate textLength x y", tspan:"dx dy lengthAdjust rotate textLength x y",
        textPath:"lengthAdjust method path side spacing startOffset textLength"
      })
    ]
  };
  const unsafe = [...words("base embed frame iframe object script").map(name => ({name,namespace:html})),
    {name:"script",namespace:svg}, {name:"use",namespace:svg}];
  const bad = () => {throw new TypeError("Invalid sanitizer configuration");};
  const state = obj => states.get(obj) || bad();
  const same = (a,b) => a.name === b.name && a.namespace === b.namespace && a.target === b.target;
  const has = (list, item) => list?.some(v => same(v,item)) ?? false;
  const data = a => !a.namespace && a.name.startsWith("data-");
  const fixed = e => (e.namespace === html && e.name === "html") ||
    (e.namespace === math && e.name === "math") || (e.namespace === svg && e.name === "svg");
  const compare = (a,b) => a === b ? 0 : a < b ? -1 : 1;
  const sort = list => list.sort((a,b) => compare(a.namespace ?? "",b.namespace ?? "") ||
    compare(a.name ?? a.target, b.name ?? b.target));
  function name(input, namespace) {
    if (typeof input === "string") return {name:input,namespace};
    if (input?.name === undefined) bad();
    const ns = input.namespace;
    return {name:`${input.name}`,namespace:ns === undefined ? namespace : ns == null || ns === "" ? null : `${ns}`};
  }
  const attribute = input => name(input, null);
  const element = input => name(input, html);
  const instruction = input => {
    const target = typeof input === "string" ? input : input?.target;
    if (target === undefined) bad();
    return {target:`${target}`};
  };
  function list(values, convert, strict = true) {
    if (values == null || typeof values === "string" || typeof values[Symbol.iterator] !== "function") bad();
    const result = [];
    for (const value of values) {
      const item = convert(value);
      if (has(result,item)) {
        if (strict) bad();
      } else result.push(item);
    }
    return sort(result);
  }
  function allowed(value, c, strict = true) {
    const e = element(value);
    if (value.attributes !== undefined) e.attributes = list(value.attributes, attribute, strict);
    if (value.removeAttributes !== undefined) e.removeAttributes = list(value.removeAttributes, attribute, strict);
    if (c.attributes) {
      if (!e.attributes && !e.removeAttributes) e.removeAttributes = [];
      const invalid = a => has(c.attributes,a) || (c.dataAttributes && data(a));
      if (strict && (e.attributes?.some(invalid) || e.removeAttributes?.some(a => !has(c.attributes,a)))) bad();
      if (e.attributes) e.attributes = e.attributes.filter(a => !invalid(a));
      if (e.removeAttributes) e.removeAttributes = e.removeAttributes.filter(a => has(c.attributes,a));
    } else {
      if (strict && e.attributes && e.removeAttributes) bad();
      if (e.attributes) {
        e.attributes = e.attributes.filter(a => !has(e.removeAttributes,a));
        delete e.removeAttributes;
      }
      else e.removeAttributes ??= [];
      const key = e.attributes ? "attributes" : "removeAttributes";
      if (strict && e[key].some(a => has(c.removeAttributes,a))) bad();
      e[key] = e[key].filter(a => !has(c.removeAttributes,a));
    }
    return e;
  }
  function config(input, safe) {
    if (input === undefined || input === "default") input = defaults;
    if (input === null) input = {};
    if (typeof input !== "object" && typeof input !== "function") bad();
    const c = {comments:input.comments === undefined ? !safe : !!input.comments,
      javascriptURLs:input.javascriptURLs === undefined ? !safe : !!input.javascriptURLs};
    function pair(key, convert, remove) {
      const other = "remove" + key[0].toUpperCase() + key.slice(1);
      if (input[key] !== undefined) {
        if (input[other] !== undefined) bad();
        c[key] = list(input[key],convert);
      } else c[other] = input[other] === undefined ? [] : list(input[other],remove ?? convert);
    }
    pair("attributes",attribute);
    if (c.attributes) {
      c.dataAttributes = input.dataAttributes === undefined ? !safe : !!input.dataAttributes;
      if (c.dataAttributes && c.attributes.some(data)) bad();
    } else if (input.dataAttributes !== undefined) bad();
    pair("elements", v => allowed(v,c),element);
    pair("processingInstructions",instruction);
    if (input.replaceWithChildrenElements !== undefined) {
      const items = list(input.replaceWithChildrenElements,element);
      if (items.some(e => fixed(e) || has(c.elements ?? c.removeElements,e))) bad();
      c.replaceWithChildrenElements = items;
    }
    return c;
  }
  function toggle(list,item,add) {
    if (!list) return false;
    const i = list.findIndex(v => same(v,item));
    if (i < 0 && !add) return false;
    if (!add) list.splice(i,1);
    else if (i < 0) { list.push(item); sort(list); }
    else {
      if (JSON.stringify(list[i]) === JSON.stringify(item)) return false;
      list[i] = item;
    }
    return true;
  }
  function set(c,key,value) {
    if (!(key in c) || c[key] === !!value) return false;
    c[key] = !!value;
    return true;
  }
  function setAttribute(c,a,allow) {
    let changed = c.attributes ? toggle(c.attributes,a,allow && !(c.dataAttributes && data(a))) :
      toggle(c.removeAttributes,a,!allow);
    if (allow && !c.attributes) return changed;
    for (const e of c.elements ?? []) {
      changed = toggle(e.attributes,a,false) || changed;
      changed = toggle(e.removeAttributes,a,false) || changed;
    }
    return changed;
  }
  function setElement(c,e,action) {
    if (action === "replace" && fixed(e)) return false;
    if (action === "replace") c.replaceWithChildrenElements ??= [];
    let changed = toggle(c.replaceWithChildrenElements,e,action === "replace");
    if (c.elements) changed = toggle(c.elements,e,action === "allow") || changed;
    else changed = toggle(c.removeElements,e,action === "remove") || changed;
    return changed;
  }
  class Sanitizer {
    constructor(input = "default") { states.set(this, config(input,false)); }
    get() { return JSON.parse(JSON.stringify(state(this))); }
    allowElement(value) {
      const c = state(this);
      if (!c.elements && (value?.attributes !== undefined || value?.removeAttributes?.length)) return false;
      return setElement(c,c.elements ? allowed(value,c,false) : element(value),"allow");
    }
    removeElement(value) { return setElement(state(this),element(value),"remove"); }
    replaceElementWithChildren(value) { return setElement(state(this),element(value),"replace"); }
    allowAttribute(value) { return setAttribute(state(this),attribute(value),true); }
    removeAttribute(value) { return setAttribute(state(this),attribute(value),false); }
    allowProcessingInstruction(value) {
      const c = state(this);
      return toggle(c.processingInstructions ?? c.removeProcessingInstructions,instruction(value),!!c.processingInstructions);
    }
    removeProcessingInstruction(value) {
      const c = state(this);
      return toggle(c.processingInstructions ?? c.removeProcessingInstructions,instruction(value),!c.processingInstructions);
    }
    setComments(value) { return set(state(this),"comments",value); }
    setJavascriptURLs(value) { return set(state(this),"javascriptURLs",value); }
    setDataAttributes(value) {
      const c = state(this);
      if (!set(c,"dataAttributes",value)) return false;
      if (value) for (const v of [c,...(c.elements ?? [])]) if (v.attributes)
        v.attributes = v.attributes.filter(a => !data(a));
      return true;
    }
    removeUnsafe() {
      const c = state(this);
      let changed = set(c,"javascriptURLs",false);
      for (const e of unsafe) changed = setElement(c,e,"remove") || changed;
      for (const proto of [HTMLElement.prototype,SVGElement.prototype,Window.prototype,HTMLBodyElement.prototype]) {
        for (const key of Object.getOwnPropertyNames(proto)) if (key.startsWith("on"))
          changed = setAttribute(c,attribute(key),false) || changed;
      }
      return changed;
    }
  }
  Object.defineProperty(Sanitizer.prototype,Symbol.toStringTag,{value:"Sanitizer",configurable:true});
  for (const key of Object.getOwnPropertyNames(Sanitizer.prototype)) if (key !== "constructor")
    Object.defineProperty(Sanitizer.prototype,key,{enumerable:true});
  const standard = config(defaults,true);
  function copyOptions(input) {
    const copy = {runScripts:!!input?.runScripts};
    const sanitizer = input?.sanitizer;
    if (sanitizer !== undefined) {
      if (states.has(sanitizer)) {
        const s = Object.create(Sanitizer.prototype);
        states.set(s,JSON.parse(JSON.stringify(state(sanitizer))));
        copy.sanitizer = s;
      } else copy.sanitizer = new Sanitizer(sanitizer);
    }
    return copy;
  }
  return {Sanitizer, copyOptions, snapshot(value,safe,fragment) {
    if (states.has(value)) return states.get(value);
    if (value === undefined || value === "default") return standard;
    // Preserve the legacy rejection of an empty unsafe fragment policy.
    if (!safe && fragment && value && Object.getPrototypeOf(value) === Object.prototype &&
        !Reflect.ownKeys(value).length) bad();
    return config(value,safe);
  }};
})
