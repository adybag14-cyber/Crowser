((sample) => {
  "use strict";
  // Each live wrapper reads through to the current content attribute. Detached
  // objects own only their serialized value. List entries can switch between
  // the two modes without changing an observable object identity.
  const data = new WeakMap(), wrappers = new WeakMap();
  const limit = 3.4028234663852886e38;
  const numberPattern = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][+-]?\d+)?/;
  const units = [null,"","%","em","ex","px","cm","mm","in","pt","pc"];
  const angles = [null,"","deg","rad","grad"];
  const factors = {"":1,px:1,cm:96/2.54,mm:96/25.4,q:96/101.6,in:96,pt:96/72,pc:16};
  const relative = ["vw","vh","vmin","vmax","rem","ch","ic","cap","lh","rlh"];
  const fail = name => { throw new DOMException(name, name); };
  function state(object) {
    const d = data.get(object);
    if (!d) throw new TypeError("Illegal invocation");
    return d;
  }
  function mutable(d) {
    if (d.readonly) fail("NoModificationAllowedError");
  }
  function finite(value) {
    const v = Math.fround(+value);
    if (!Number.isFinite(v)) throw new TypeError("Expected a finite float");
    return v;
  }
  function clamped(n) { return Math.fround(Math.max(-limit, Math.min(limit, n))); }
  function serialized(n) {
    const v = clamped(n);
    if (!v) return "0";
    // Shortest decimal that round-trips through WebIDL float conversion.
    if (Number.isInteger(v) && Math.abs(v) < 1e8) return String(v);
    for (let i=1; i<=9; ++i) {
      const x = Number(v.toPrecision(i));
      if (Math.fround(x) === v) return String(x);
    }
    return String(v);
  }
  function make(Type, value) {
    const object = Object.create(Type.prototype);
    data.set(object, value);
    return object;
  }
  function constants(Type, prefix, names) {
    names.forEach((name, value) => {
      for (const target of [Type, Type.prototype])
        Object.defineProperty(target, prefix + name, {value, enumerable:true});
    });
  }
  function attr(d) {
    return (d.readonly ? sample.call(d.el,d.name) : undefined) ?? d.el.getAttribute(d.name) ?? d.initial;
  }
  function read(d) {
    if (d.list) sync(d.list);
    return d.list || !d.el ? d.raw : attr(d);
  }
  function write(d, value) {
    mutable(d);
    if (d.list) sync(d.list);
    if (d.list) {
      d.raw = value;
      commit(d.list);
    } else if (d.el) d.el.setAttribute(d.name, value);
    else d.raw = value;
  }
  function parsed(raw, angle) {
    const s = raw.trim(), match = numberPattern.exec(s);
    if (!match || !Number.isFinite(Math.fround(Number(match[0])))) return null;
    const u = s.slice(match[0].length).toLowerCase();
    if (!(angle ? angles.includes(u) || u === "turn" :
                 units.includes(u) || relative.includes(u) || u === "q")) return null;
    return [Math.fround(+match[0]), u];
  }
  function measured(d) {
    return parsed(read(d), d.angle) || parsed(d.initial || "0", d.angle) || [0,""];
  }
  function direction(d) {
    const svg = d.el && d.el.ownerSVGElement;
    let w = innerWidth, h = innerHeight;
    if (svg) {
      const view = box(svg.getAttribute("viewBox"));
      if (view && view[2] > 0 && view[3] > 0) {
        w = view[2]; h = view[3];
      } else {
        const outer = svg.getBoundingClientRect();
        w = outer.width || svg.width.baseVal.value;
        h = outer.height || svg.height.baseVal.value;
      }
    }
    if (/^(y[12]?|dy|cy|ry|fy|refY|height|markerHeight)$/.test(d.name)) return h;
    if (/^(x[12]?|dx|cx|rx|fx|refX|width|markerWidth)$/.test(d.name)) return w;
    return Math.hypot(w,h) / Math.SQRT2;
  }
  function ratio(d, u) {
    if (d.angle) return u === "rad" ? 180/Math.PI : u === "grad" ? 0.9 : u === "turn" ? 360 : 1;
    if (Object.hasOwn(factors,u)) return factors[u];
    if (u === "%") return d.el ? direction(d) / 100 : 1;
    if (u === "vw") return innerWidth / 100;
    if (u === "vh") return innerHeight / 100;
    if (u === "vmin") return Math.min(innerWidth,innerHeight) / 100;
    if (u === "vmax") return Math.max(innerWidth,innerHeight) / 100;
    const root = document.documentElement;
    const el = u === "rem" || u === "rlh" ? root : d.el || root;
    const style = el && getComputedStyle(el);
    const size = style ? parseFloat(style.fontSize) : NaN;
    const em = Number.isFinite(size) ? size : 16;
    if (u === "lh" || u === "rlh") return parseFloat(style?.lineHeight) || 1.2 * em;
    if (u === "ex" || u === "ch") return em / 2;
    if (u === "cap") return 0.7 * em;
    return em;
  }
  function convert(d, v, u) {
    const k = ratio(d,u);
    return k ? clamped(v / k) : 0;
  }
  function suffix(d, t) {
    const s = (d.angle ? angles : units)[(+t) & 65535];
    if (s == null) fail("NotSupportedError");
    return s;
  }
  function installUnits(Type) {
    const methods = {
      get unitType() {
        const d = state(this);
        return Math.max(0,(d.angle ? angles : units).indexOf(measured(d)[1]));
      },
      get value() {
        const d = state(this), [v,u] = measured(d);
        return clamped(v * ratio(d,u));
      },
      set value(x) {
        const d = state(this), v = finite(x);
        mutable(d);
        const u = measured(d)[1];
        write(d, serialized(convert(d,v,u)) + u);
      },
      get valueInSpecifiedUnits() { return measured(state(this))[0]; },
      set valueInSpecifiedUnits(x) {
        const d = state(this);
        write(d, serialized(finite(x)) + measured(d)[1]);
      },
      get valueAsString() {
        const [v,u] = measured(state(this));
        return serialized(v) + u;
      },
      set valueAsString(x) {
        const d = state(this), pair = parsed(String(x),d.angle);
        mutable(d);
        if (!pair) fail("SyntaxError");
        write(d, serialized(pair[0]) + pair[1]);
      },
      newValueSpecifiedUnits(t, x) {
        if (arguments.length < 2) throw new TypeError("Expected two arguments");
        const d = state(this), v = finite(x);
        mutable(d);
        write(d,serialized(v) + suffix(d,t));
      },
      convertToSpecifiedUnits(t) {
        if (!arguments.length) throw new TypeError("Expected a unit");
        const d = state(this);
        mutable(d);
        const u = suffix(d,t), [v,old] = measured(d);
        if (u !== old) write(d,serialized(convert(d,v * ratio(d,old),u)) + u);
      }
    };
    Object.defineProperties(Type.prototype, Object.getOwnPropertyDescriptors(methods));
  }
  class SVGLength { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAngle { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGNumber {
    constructor() { throw new TypeError("Illegal constructor"); }
    get value() { return Math.fround(+read(state(this))); }
    set value(x) { write(state(this),serialized(finite(x))); }
  }
  installUnits(SVGLength);
  installUnits(SVGAngle);
  constants(SVGLength,"SVG_LENGTHTYPE_",["UNKNOWN","NUMBER","PERCENTAGE","EMS","EXS","PX","CM","MM","IN","PT","PC"]);
  constants(SVGAngle,"SVG_ANGLETYPE_",["UNKNOWN","UNSPECIFIED","DEG","RAD","GRAD"]);
  function box(s) {
    if (!s) return null;
    const parts = s.trim().split(/(?:\s*,\s*|\s+)/).map(Number);
    return parts.length === 4 && parts.every(Number.isFinite) ? parts : null;
  }
  class SVGRect { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGPoint {
    constructor() { throw new TypeError("Illegal constructor"); }
    matrixTransform(m) {
      const mat = DOMMatrix.fromMatrix(m);
      return point(this.x*mat.a + this.y*mat.c + mat.e,this.x*mat.b + this.y*mat.d + mat.f);
    }
  }
  function point(x,y) {
    return make(SVGPoint,{raw: serialized(x) + "," + serialized(y)});
  }
  function fields(Type, names, parse, sep) {
    names.forEach((key, i) => Object.defineProperty(Type.prototype,key,{
      enumerable:true,configurable:true,
      get() { return Math.fround(parse(read(state(this)))[i]); },
      set(x) {
        const d = state(this), v = finite(x), values = parse(read(d));
        values[i] = v;
        write(d, values.map(serialized).join(sep));
      }
    }));
  }
  fields(SVGRect,["x","y","width","height"],s=>box(s) || [0,0,0,0]," ");
  fields(SVGPoint,["x","y"],s=>s.split(",").map(Number),",");
  // A list object owns item wrappers, never the other way round once an
  // item is removed. A change through setAttribute keeps surviving indices.
  function split(s, Type) {
    s = s.trim();
    const parts = [];
    while (s.length) {
      const match = numberPattern.exec(s);
      if (!match || !Number.isFinite(Math.fround(+match[0]))) {
        if (Type === SVGPoint) break;
        return [];
      }
      let value = serialized(+match[0]);
      s = s.slice(match[0].length);
      if (Type === SVGLength) {
        const unit = /^[a-zA-Z]+|^%/.exec(s);
        if (unit) {
          if (!parsed(match[0]+unit[0],false)) return [];
          value += unit[0].toLowerCase();
          s = s.slice(unit[0].length);
        }
      }
      parts.push(value);
      if (!s) break;
      if (!/^[,\s+-]/.test(s)) {
        if (Type === SVGPoint) break;
        return [];
      }
      s = s.trimStart();
      if (s.startsWith(",")) {
        s = s.slice(1).trimStart();
        if (!s && Type !== SVGPoint) return [];
      }
    }
    if (Type !== SVGPoint) return parts;
    const points = [];
    for (let i=1; i<parts.length; i+=2) points.push(parts[i-1]+","+parts[i]);
    return points;
  }
  function detach(item) {
    const d = state(item);
    d.list = d.el = null;
    d.readonly = false;
    return item;
  }
  function attach(list, item) {
    Object.assign(state(item), {list, el:list.el, name:list.name, readonly:list.readonly});
    return item;
  }
  function sync(list) {
    const s = attr(list);
    if (s === list.last) return list;
    const parts = split(s,list.Type);
    list.last = s;
    const items = list.items;
    while (items.length > parts.length) detach(items.pop());
    for (let i=0; i<parts.length; ++i) {
      if (items[i]) state(items[i]).raw = parts[i];
      else items.push(attach(list, make(list.Type,{raw:parts[i]})));
    }
    return list;
  }
  function commit(list) {
    list.last = list.items.map(item => state(item).raw).join(" ");
    list.el.setAttribute(list.name,list.last);
  }
  function entry(list,item) {
    const d = state(item);
    if (!(item instanceof list.Type)) throw new TypeError("Invalid item type");
    mutable(list);
    const raw = read(d);
    return attach(list,d.el || d.readonly ? make(list.Type,{raw}) : item);
  }
  function checked(list,index) {
    const i = index >>> 0;
    if (i >= list.items.length) fail("IndexSizeError");
    return i;
  }
  const methods = {
    get numberOfItems() { return sync(state(this)).items.length; },
    get length() { return sync(state(this)).items.length; },
    clear() {
      const list = sync(state(this));
      mutable(list);
      list.items.forEach(detach);
      list.items.length = 0;
      commit(list);
    },
    initialize(item) {
      const list = sync(state(this)), added = entry(list,item);
      list.items.forEach(detach);
      list.items = [added];
      commit(list);
      return added;
    },
    getItem(index) {
      if (!arguments.length) throw new TypeError("Missing index");
      const list = sync(state(this));
      return list.items[checked(list,index)];
    },
    insertItemBefore(item,index) {
      if (arguments.length < 2) throw new TypeError("Missing index");
      const i = index >>> 0, list = sync(state(this)), added = entry(list,item);
      list.items.splice(i,0,added);
      commit(list);
      return added;
    },
    replaceItem(item,index) {
      if (arguments.length < 2) throw new TypeError("Missing index");
      const list = sync(state(this));
      if (!(item instanceof list.Type)) throw new TypeError("Invalid item type");
      mutable(list);
      const i = checked(list,index), added = entry(list,item);
      detach(list.items[i]);
      list.items[i] = added;
      commit(list);
      return added;
    },
    removeItem(index) {
      if (!arguments.length) throw new TypeError("Missing index");
      const list = sync(state(this));
      mutable(list);
      const item = detach(list.items.splice(checked(list,index),1)[0]);
      commit(list);
      return item;
    },
    appendItem(item) {
      const list = sync(state(this)), added = entry(list,item);
      list.items.push(added);
      commit(list);
      return added;
    },
    [Symbol.iterator]() { return Array.prototype.values.call(this); }
  };
  class SVGLengthList { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGNumberList { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGPointList { constructor() { throw new TypeError("Illegal constructor"); } }
  for (const Type of [SVGLengthList, SVGNumberList, SVGPointList])
    Object.defineProperties(Type.prototype,Object.getOwnPropertyDescriptors(methods));
  const indexed = p => typeof p === "string" && String(p >>> 0) === p && +p < 4294967295;
  function list(Type, item, d) {
    d.Type = item;
    d.items = [];
    const target = make(Type,d);
    const proxy = new Proxy(target, {
      get(obj,key,receiver) {
        if (indexed(key)) return sync(d).items[+key];
        return Reflect.get(obj,key,receiver);
      },
      has(obj,key) {
        if (indexed(key)) return +key < sync(d).items.length;
        return Reflect.has(obj,key);
      },
      set(obj,key,value,receiver) {
        if (!indexed(key)) return Reflect.set(obj,key,value,receiver);
        methods.replaceItem.call(obj,value,+key);
        return true;
      },
      getOwnPropertyDescriptor(obj,key) {
        if (indexed(key) && +key < sync(d).items.length)
          return {enumerable:true,configurable:true,writable:true,value:d.items[+key]};
        return Reflect.getOwnPropertyDescriptor(obj,key);
      },
      ownKeys(obj) { return sync(d).items.map((v,i)=>String(i)).concat(Reflect.ownKeys(obj)); }
    });
    data.set(proxy,d);
    return proxy;
  }
  const alignments = ["unknown","none","xMinYMin","xMidYMin","xMaxYMin","xMinYMid",
                      "xMidYMid","xMaxYMid","xMinYMax","xMidYMax","xMaxYMax"];
  const modes = ["unknown","meet","slice"];
  function aspect(d) {
    const parts = read(d).trim().split(/\s+/);
    const n = alignments.indexOf(parts[0]);
    return [n > 0 ? n : 6,parts[1] === "slice" ? 2 : 1];
  }
  function editAspect(d,i,x) {
    const n = (+x) & 65535;
    mutable(d);
    if (!n || n >= (i ? modes : alignments).length) throw new TypeError("Unknown aspect ratio");
    const a = aspect(d);
    a[i] = n;
    write(d,alignments[a[0]] + (a[0] === 1 ? "" : " " + modes[a[1]]));
  }
  class SVGPreserveAspectRatio {
    constructor() { throw new TypeError("Illegal constructor"); }
    get align() { return aspect(state(this))[0]; }
    set align(x) { editAspect(state(this),0,x); }
    get meetOrSlice() { return aspect(state(this))[1]; }
    set meetOrSlice(x) { editAspect(state(this),1,x); }
  }
  constants(SVGPreserveAspectRatio,"SVG_PRESERVEASPECTRATIO_",alignments.map(s=>s.toUpperCase()));
  constants(SVGPreserveAspectRatio,"SVG_MEETORSLICE_",modes.map(s=>s.toUpperCase()));
  function initial(tag,key) {
    if (tag === "svg" && (key === "width" || key === "height")) return "100%";
    if (tag === "linearGradient") return key === "x2" ? "100%" : "0%";
    if (tag === "radialGradient") return key === "fr" ? "0%" : "50%";
    if (tag === "marker" && (key === "markerWidth" || key === "markerHeight")) return "3";
    return "0";
  }
  class SVGAnimatedLength { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAnimatedAngle { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAnimatedRect { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAnimatedPreserveAspectRatio { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAnimatedLengthList { constructor() { throw new TypeError("Illegal constructor"); } }
  class SVGAnimatedNumberList { constructor() { throw new TypeError("Illegal constructor"); } }
  function scalar(d) {
    const s = attr(d).trim();
    if (d.name === "offset" && s.endsWith("%")) return Math.fround(+s.slice(0,-1)/100) || 0;
    const n = Math.fround(+s);
    return Number.isFinite(n) ? n : 0;
  }
  class SVGAnimatedNumber {
    constructor() { throw new TypeError("Illegal constructor"); }
    get baseVal() { return scalar(state(this)); }
    set baseVal(x) { write(state(this),serialized(finite(x))); }
    get animVal() { return scalar({...state(this),readonly:true}); }
  }
  for (const Type of [SVGAnimatedLength,SVGAnimatedAngle,SVGAnimatedRect,SVGAnimatedPreserveAspectRatio,
                      SVGAnimatedLengthList,SVGAnimatedNumberList]) {
    for (const key of ["baseVal","animVal"])
      Object.defineProperties(Type.prototype,Object.getOwnPropertyDescriptors({
        get [key]() { return state(this)[key]; }
      }));
  }
  function build(el,key) {
    const tag = el.localName;
    if (key === "points" || key === "animatedPoints") {
      return list(SVGPointList, SVGPoint, {el,name:"points",initial:"",readonly:key === "animatedPoints"});
    }
    if (key === "offset" || key === "pathLength")
      return make(SVGAnimatedNumber,{el,name:key,initial:"0"});
    let Animated = SVGAnimatedLength, Type = SVGLength, Item;
    const d = {el,name:key,initial:initial(tag,key)};
    if (key === "orientAngle") {
      Animated = SVGAnimatedAngle; Type = SVGAngle; d.name = "orient"; d.angle = true;
    } else if (key === "viewBox") {
      Animated = SVGAnimatedRect; Type = SVGRect; d.initial = "0 0 0 0";
    } else if (key === "preserveAspectRatio") {
      Animated = SVGAnimatedPreserveAspectRatio; Type = SVGPreserveAspectRatio; d.initial = "xMidYMid meet";
    } else if (key === "rotate") {
      Animated = SVGAnimatedNumberList; Type = SVGNumberList; Item = SVGNumber; d.initial = "";
    } else if ((tag === "text" || tag === "tspan") && /^(x|y|dx|dy)$/.test(key)) {
      Animated = SVGAnimatedLengthList; Type = SVGLengthList; Item = SVGLength; d.initial = "";
    }
    const value = state => Item ? list(Type,Item,state) : make(Type,state);
    return make(Animated,{baseVal:value(d),animVal:value({...d,readonly:true})});
  }
  const api = {SVGLength, SVGAngle, SVGNumber, SVGRect, SVGPoint, SVGPreserveAspectRatio,
    SVGLengthList, SVGNumberList, SVGPointList, SVGAnimatedLength, SVGAnimatedAngle,
    SVGAnimatedRect, SVGAnimatedNumber, SVGAnimatedPreserveAspectRatio,
    SVGAnimatedLengthList, SVGAnimatedNumberList};
  for (const [name, Type] of Object.entries(api)) {
    Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for (const key of Object.getOwnPropertyNames(Type.prototype)) {
      if (key !== "constructor") Object.defineProperty(Type.prototype,key,{enumerable:true});
    }
  }
  return Object.assign(api,{
    SVGMatrix:DOMMatrix,
    animated(el,key,type,name,initial) {
      const d = {el,name,initial};
      if (type === "Length" || type === "PreserveAspectRatio") return build(el,key);
      if (type === "NumberList") return make(SVGAnimatedNumberList,{
        baseVal:list(SVGNumberList,SVGNumber,d),
        animVal:list(SVGNumberList,SVGNumber,{...d,readonly:true})
      });
    },
    reflect(key) {
      let map = wrappers.get(this);
      if (!map) wrappers.set(this,map = Object.create(null));
      return map[key] || (map[key] = build(this,key));
    },
    createSVGLength() { return make(SVGLength,{raw:"0"}); },
    createSVGNumber() { return make(SVGNumber,{raw:"0"}); },
    createSVGAngle() { return make(SVGAngle,{raw:"0",angle:true}); },
    createSVGRect() { return make(SVGRect,{raw:"0 0 0 0"}); },
    createSVGPoint() { return point(0,0); },
    createSVGMatrix() { return new DOMMatrix(); },
    setOrientToAuto() { this.setAttribute("orient","auto"); },
    setOrientToAngle(a) {
      if (!(a instanceof SVGAngle)) throw new TypeError("Expected an SVGAngle");
      this.setAttribute("orient",a.valueAsString);
    }
  });
})
