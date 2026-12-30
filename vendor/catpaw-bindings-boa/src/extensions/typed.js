// Numeric values and property maps backed by the page's CSSStyleDeclaration.
// Parsing declarations delegates to the engine, including CSS.supports checks.
((computedProperty) => {
  "use strict";
  const syntax = (message) => new DOMException(message, "SyntaxError");
  const finite = (x) => {
    x = +x;
    if (!Number.isFinite(x)) throw new TypeError("Expected a finite number");
    return x;
  };
  const units = Object.create(null);
  const define = (type, factors) => {
    for (const [unit, factor] of Object.entries(factors)) units[unit] = { type, factor };
  };
  define(null, { number: 1 });
  define("percent", { percent: 1 });
  define("length", {
    px: 1,
    in: 96,
    cm: 96 / 2.54,
    mm: 96 / 25.4,
    q: 96 / 101.6,
    pt: 4 / 3,
    pc: 16,
  });
  define("angle", { deg: 1, grad: 0.9, rad: 180 / Math.PI, turn: 360 });
  define("time", { s: 1, ms: 0.001 });
  define("frequency", { hz: 1, khz: 1000 });
  define("resolution", { dppx: 1, dpi: 1 / 96, dpcm: 2.54 / 96 });
  define("flex", { fr: 1 });
  for (const prefix of ["", "s", "l", "d"]) {
    for (const suffix of ["w", "h", "i", "b", "min", "max"])
      units[prefix + "v" + suffix] = { type: "length" };
  }
  for (const u of "em rem ex rex cap rcap ch rch ic ric lh rlh cqw cqh cqi cqb cqmin cqmax".split(
    " ",
  ))
    units[u] = { type: "length" };
  const unitName = (name) => {
    const unit = String(name).toLowerCase();
    if (!Object.hasOwn(units, unit)) throw new TypeError("Unknown CSS unit");
    return unit;
  };
  const property = (value) => {
    const name = String(value);
    if (name.startsWith("--") && name.length > 2) return name;
    if (!name || !CSS.supports(name, "initial")) throw new TypeError("Unsupported CSS property");
    return name.toLowerCase();
  };
  const declarations = new WeakMap();
  const split = (text, delimiter) => {
    const list = [];
    let depth = 0,
      quote = "",
      start = 0;
    for (let i = 0; i < text.length; i++) {
      const c = text[i];
      if (c === "\\") {
        i++;
        continue;
      }
      if (quote) {
        if (c === quote) quote = "";
        continue;
      }
      if (c === "'" || c === '"') quote = c;
      else if (c === "(") depth++;
      else if (c === ")") depth--;
      else if (!depth && c === delimiter) {
        list.push(text.slice(start, i).trim());
        start = i + 1;
      }
    }
    list.push(text.slice(start).trim());
    return list;
  };
  const multiple = new Set(
    (
      "animation-delay animation-duration animation-timing-function animation-name " +
      "transition-duration transition-timing-function transition-delay " +
      "background-image background-size background-position background-repeat mask-image " +
      "background-attachment background-clip background-origin"
    ).split(" "),
  );
  class CSSStyleValue {
    constructor() {
      if (new.target === CSSStyleValue) throw new TypeError("Illegal constructor");
    }
    static parse(name, text) {
      return CSSStyleValue.parseAll(name, text)[0];
    }
    static parseAll(name, text) {
      const key = property(name);
      const style = document.createElement("div").style;
      style.setProperty(key, String(text));
      const value = style.getPropertyValue(key);
      if (!value) throw new TypeError("Invalid CSS value");
      return reifyAll(
        key,
        typeof text === "string" && /^calc\(/i.test(text.trim()) ? text.trim() : value,
      );
    }
    toString() {
      const record = declarations.get(this);
      if (!record) throw new TypeError("Illegal invocation");
      return record.text;
    }
  }
  class CSSImageValue extends CSSStyleValue {
    constructor() {
      super();
      throw new TypeError("Illegal constructor");
    }
  }
  class CSSKeywordValue extends CSSStyleValue {
    constructor(value) {
      super();
      if (!arguments.length) throw new TypeError("Missing keyword");
      this.value = value;
    }
    get value() {
      return this._value;
    }
    set value(value) {
      const s = String(value);
      if (!s) throw new TypeError("Empty keyword");
      this._value = s;
    }
    toString() {
      return ["inherit", "initial", "unset", "revert", "revert-layer"].includes(
        this.value.toLowerCase(),
      )
        ? this.value.toLowerCase()
        : CSS.escape(this.value);
    }
  }
  class CSSVariableReferenceValue {
    constructor(variable, fallback = null) {
      this.variable = variable;
      if (fallback !== null && !(fallback instanceof CSSUnparsedValue))
        throw new TypeError("Invalid fallback");
      Object.defineProperty(this, "fallback", { value: fallback });
    }
    set variable(name) {
      name = String(name);
      if (!name.startsWith("--")) throw new TypeError("Expected custom property");
      this._variable = name;
    }
    get variable() {
      return this._variable;
    }
  }
  const unparsedPart = (value) =>
    value instanceof CSSVariableReferenceValue ? value : String(value);
  const stringifying = new WeakSet();
  class CSSUnparsedValue extends CSSStyleValue {
    constructor(parts) {
      super();
      if (!parts || typeof parts[Symbol.iterator] !== "function")
        throw new TypeError("Expected a sequence");
      const data = Array.from(parts, unparsedPart);
      Object.defineProperty(this, "_data", { value: data });
      return new Proxy(this, {
        get(obj, name, receiver) {
          if (typeof name === "string" && /^(0|[1-9]\d*)$/.test(name)) return data[+name];
          return Reflect.get(obj, name, receiver);
        },
        has(obj, index) {
          if (typeof index === "string" && /^(0|[1-9]\d*)$/.test(index)) return +index < data.length;
          return Reflect.has(obj, index);
        },
        ownKeys(obj) {
          return data.map((_, i)=>String(i)).concat(Reflect.ownKeys(obj));
        },
        getOwnPropertyDescriptor(obj, index) {
          if (typeof index === "string" && /^(0|[1-9]\d*)$/.test(index) && +index < data.length)
            return {value:data[+index], enumerable:true, writable:true, configurable:true};
          return Reflect.getOwnPropertyDescriptor(obj, index);
        },
        set(obj, name, value, receiver) {
          if (typeof name === "string" && /^(0|[1-9]\d*)$/.test(name)) {
            if (+name > data.length) throw new RangeError("CSSUnparsedValue index out of bounds");
            data[+name] = unparsedPart(value);
            return true;
          }
          return Reflect.set(obj, name, value, receiver);
        },
      });
    }
    get length() {
      return this._data.length;
    }
    toString() {
      if (stringifying.has(this)) throw new TypeError("Circular CSS variable");
      stringifying.add(this);
      try {
        return this._data
          .map((v) =>
            typeof v === "string"
              ? v
              : "var(" +
                CSS.escape(v.variable) +
                (v.fallback === null ? "" : "," + v.fallback) +
                ")",
          )
          .join("");
      } finally {
        stringifying.delete(this);
      }
    }
  }
  function unparsed(text, depth = 0) {
    if (depth >= 32) return new CSSUnparsedValue([text]);
    const parts = [];
    let start = 0;
    for (let i = 0; i < text.length; i++) {
      if (text.slice(i, i + 4).toLowerCase() !== "var(") continue;
      let end = i + 4,
        level = 1;
      for (; end < text.length && level; end++) {
        if (text[end] === "(") level++;
        else if (text[end] === ")") level--;
      }
      if (level) break;
      const body = text.slice(i + 4, end - 1),
        comma = body.indexOf(",");
      const key = (comma < 0 ? body : body.slice(0, comma)).trim();
      if (!key.startsWith("--")) continue;
      if (i > start) parts.push(text.slice(start, i));
      parts.push(
        new CSSVariableReferenceValue(
          key,
          comma < 0 ? null : unparsed(body.slice(comma + 1), depth + 1),
        ),
      );
      start = end;
      i = end - 1;
    }
    if (start < text.length) parts.push(text.slice(start));
    return new CSSUnparsedValue(parts);
  }
  const numberish = (x) => (x instanceof CSSNumericValue ? x : new CSSUnitValue(x, "number"));
  const addTypes = (list) => {
    const type = list[0].type();
    for (const value of list.slice(1)) {
      const next = value.type();
      if (JSON.stringify(type) === JSON.stringify(next)) continue;
      if (type.percent === 1 && Object.keys(next).length === 1 && next.percent === undefined) {
        delete type.percent;
        Object.assign(type, next);
        type.percentHint = Object.keys(next)[0];
      } else if (next.percent === 1 && Object.keys(type).length) {
        type.percentHint = Object.keys(type)[0];
      } else if (type.percentHint && type[type.percentHint] === next[type.percentHint]) continue;
      else throw new TypeError("Incompatible unit types");
    }
    return type;
  };
  const unitPattern = /^([+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?)([a-z]+|%)?$/i;
  function literal(text) {
    const match = unitPattern.exec(text);
    if (!match || match[2]?.toLowerCase() === "number" || match[2]?.toLowerCase() === "percent")
      return;
    try {
      return new CSSUnitValue(+match[1], match[2] === "%" ? "percent" : match[2] || "number");
    } catch {
      return;
    }
  }
  // Parse nested CSS math directly, without executing input as script.
  function parseMath(source) {
    if (!/^(?:calc|min|max|clamp)\(/i.test(source)) throw syntax("Expected a CSS math function");
    let pos = 0,
      depth = 0;
    const fail = () => {
      throw syntax("Invalid CSS expression");
    };
    const skip = () => {
      while (/\s/.test(source[pos] || "")) pos++;
    };
    function token() {
      skip();
      const tail = source.slice(pos);
      const start = /^(calc|min|max|clamp)?\(/i.exec(tail);
      if (start) {
        if (++depth > 64) fail();
        pos += start[0].length;
        const fn = (start[1] || "").toLowerCase();
        const values = [sum()];
        while (source[pos] === ",") {
          pos++;
          values.push(sum());
        }
        if (source[pos++] !== ")") fail();
        depth--;
        if (fn === "min") return new CSSMathMin(...values);
        if (fn === "max") return new CSSMathMax(...values);
        if (fn === "clamp") {
          if (values.length !== 3) fail();
          return new CSSMathClamp(...values);
        }
        if (values.length !== 1) fail();
        const child = values[0];
        return child instanceof CSSUnitValue && fn === "calc" ? new CSSMathSum(child) : child;
      }
      const match = /^[+-]?(?:\d*\.\d+|\d+)(?:e[+-]?\d+)?(?:[a-z]+|%)?/i.exec(tail);
      if (!match) fail();
      pos += match[0].length;
      return literal(match[0]) || fail();
    }
    function product() {
      const factors = [token()];
      skip();
      while (source[pos] === "*" || source[pos] === "/") {
        const op = source[pos++],
          x = token();
        factors.push(op === "/" ? new CSSMathInvert(x) : x);
        skip();
      }
      return factors.length === 1 ? factors[0] : new CSSMathProduct(...factors);
    }
    function sum() {
      const list = [product()];
      while (source[pos] === "+" || source[pos] === "-") {
        if (!/\s/.test(source[pos - 1]) || !/\s/.test(source[pos + 1])) fail();
        const op = source[pos++],
          term = product();
        list.push(op === "-" ? new CSSMathNegate(term) : term);
      }
      return list.length === 1 ? list[0] : new CSSMathSum(...list);
    }
    try {
      const value = token();
      skip();
      if (pos !== source.length) fail();
      return value;
    } catch (e) {
      if (e instanceof TypeError) fail();
      throw e;
    }
  }
  function negate(x) {
    if (x instanceof CSSUnitValue) return new CSSUnitValue(-x.value, x.unit);
    return x instanceof CSSMathNegate ? x.value : new CSSMathNegate(x);
  }
  function invert(x) {
    if (x instanceof CSSUnitValue && x.unit === "number") {
      if (!x.value) throw new RangeError("Division by zero");
      return new CSSUnitValue(1 / x.value, "number");
    }
    return x instanceof CSSMathInvert ? x.value : new CSSMathInvert(x);
  }
  function math(Ctor, items) {
    const first = items[0];
    if (Ctor === CSSMathProduct && items.every((x) => x instanceof CSSUnitValue)) {
      const dimensional = items.filter((x) => x.unit !== "number");
      if (dimensional.length <= 1)
        return new CSSUnitValue(
          items.reduce((a, b) => a * b.value, 1),
          dimensional[0]?.unit || "number",
        );
    } else if (items.every((x) => x instanceof CSSUnitValue && x.unit === first.unit)) {
      const numbers = items.map((x) => x.value);
      return new CSSUnitValue(
        Ctor === CSSMathMin
          ? Math.min(...numbers)
          : Ctor === CSSMathMax
            ? Math.max(...numbers)
            : numbers.reduce((a, b) => a + b, 0),
        first.unit,
      );
    }
    const rest = first instanceof Ctor ? [...first.values, ...items.slice(1)] : items;
    return new Ctor(...rest);
  }
  class CSSNumericValue extends CSSStyleValue {
    constructor() {
      super();
      if (new.target === CSSNumericValue) throw new TypeError("Illegal constructor");
    }
    static parse(text) {
      const s = String(text).trim();
      const n = literal(s);
      if (n) return n;
      return parseMath(s);
    }
    add(...args) {
      return math(CSSMathSum, [this, ...args.map(numberish)]);
    }
    sub(...args) {
      return math(CSSMathSum, [this, ...args.map(numberish).map(negate)]);
    }
    mul(...args) {
      return math(CSSMathProduct, [this, ...args.map(numberish)]);
    }
    div(...args) {
      return math(CSSMathProduct, [this, ...args.map(numberish).map(invert)]);
    }
    min(...args) {
      return math(CSSMathMin, [this, ...args.map(numberish)]);
    }
    max(...args) {
      return math(CSSMathMax, [this, ...args.map(numberish)]);
    }
    equals(...values) {
      return values
        .map(numberish)
        .every((v) => v.constructor === this.constructor && String(v) === String(this));
    }
    toSum(...names) {
      const units = names.map(unitName);
      const terms = this instanceof CSSMathSum ? [...this.values] : [this];
      if (!units.length) {
        const grouped = new Map();
        for (const x of terms) {
          if (!(x instanceof CSSUnitValue)) throw new TypeError("Not a simple sum");
          grouped.set(x.unit, (grouped.get(x.unit) || 0) + x.value);
        }
        const keys = [...grouped.keys()].sort();
        return new CSSMathSum(...keys.map((u) => new CSSUnitValue(grouped.get(u), u)));
      }
      const result = units.map((u) => new CSSUnitValue(0, u));
      for (const term of terms) {
        let ok = false;
        for (const candidate of result) {
          try {
            candidate.value += term.to(candidate.unit).value;
            ok = true;
            break;
          } catch {}
        }
        if (!ok) throw new TypeError("No matching unit");
      }
      return new CSSMathSum(...result);
    }
    to(unit) {
      unit = unitName(unit);
      if (this instanceof CSSMathSum || this instanceof CSSMathMin || this instanceof CSSMathMax)
        return math(
          this.constructor,
          [...this.values].map((x) => x.to(unit)),
        );
      if (this instanceof CSSMathNegate) return negate(this.value.to(unit));
      if (this instanceof CSSMathClamp)
        return new CSSUnitValue(
          Math.max(
            this.lower.to(unit).value,
            Math.min(this.value.to(unit).value, this.upper.to(unit).value),
          ),
          unit,
        );
      if (this instanceof CSSMathProduct) {
        // Retain the original product syntax for serialization. During
        // conversion a dimensionless reciprocal contributes a scalar.
        const factors=[...this.values].map(v=>v instanceof CSSMathInvert &&
          v.value instanceof CSSUnitValue && v.value.unit==="number" && v.value.value!==0
          ? invert(v.value):v);
        const simple = math(CSSMathProduct, factors);
        if (simple instanceof CSSUnitValue) return simple.to(unit);
      }
      throw new TypeError("Not a single unit");
    }
  }
  class CSSUnitValue extends CSSNumericValue {
    constructor(value, unit) {
      super();
      this.value = value;
      Object.defineProperty(this, "_unit", { value: unitName(unit) });
    }
    get value() {
      return this._value;
    }
    set value(v) {
      this._value = finite(v);
    }
    get unit() {
      return this._unit;
    }
    type() {
      const t = units[this.unit].type;
      return t ? { [t]: 1 } : {};
    }
    to(name) {
      const target = unitName(name),
        a = units[this.unit],
        b = units[target];
      if (target === this.unit) return new CSSUnitValue(this.value, target);
      if (a.type !== b.type || !a.factor || !b.factor) throw new TypeError("Incompatible unit");
      return new CSSUnitValue((this.value * a.factor) / b.factor, target);
    }
    toString() {
      const u = this.unit;
      return String(this.value) + (u === "number" ? "" : u === "percent" ? "%" : u);
    }
  }
  const token = Symbol();
  class CSSNumericArray {
    constructor(key, values) {
      if (key !== token) throw new TypeError("Illegal constructor");
      Object.defineProperty(this, "length", { value: values.length });
      values.forEach((x, i) => Object.defineProperty(this, i, { value: x, enumerable: true }));
    }
  }
  // Web IDL value iterables expose the standard Array iteration methods.
  for (const ctor of [CSSNumericArray, CSSUnparsedValue]) {
    for (const key of ["entries", "keys", "values", "forEach", Symbol.iterator]) {
      Object.defineProperty(ctor.prototype, key, {
        value:Array.prototype[key], writable:true, configurable:true,
        enumerable: key !== Symbol.iterator
      });
    }
  }
  class CSSMathValue extends CSSNumericValue {
    constructor(operator) {
      super();
      if (new.target === CSSMathValue) throw new TypeError("Illegal constructor");
      Object.defineProperty(this, "operator", { value: operator });
    }
    type() {
      return { ...this._type };
    }
  }
  const multi = (operator) =>
    class extends CSSMathValue {
      constructor(...args) {
        super(operator);
        if (!args.length) throw syntax("Expected at least one value");
        const values = args.map(numberish);
        Object.defineProperty(this, "values", { value: new CSSNumericArray(token, values) });
        if (operator === "product") {
          this._type = {};
          for (const v of values)
            for (const [key, n] of Object.entries(v.type()))
              this._type[key] = key === "percentHint" ? n : (this._type[key] || 0) + n;
        } else this._type = addTypes(values);
      }
      toString() {
        const list = [...this.values];
        if (operator === "min" || operator === "max") return operator + "(" + list.join(", ") + ")";
        const join = operator === "sum" ? " + " : " * ";
        return (
          "calc(" +
          list
            .map((v, i) =>
              i && v instanceof CSSMathNegate
                ? " - " + v.value
                : i && v instanceof CSSMathInvert
                  ? " / " + v.value
                  : (i ? join : "") + v,
            )
            .join("") +
          ")"
        );
      }
    };
  class CSSMathSum extends multi("sum") {}
  class CSSMathProduct extends multi("product") {}
  class CSSMathMin extends multi("min") {}
  class CSSMathMax extends multi("max") {}
  class CSSMathNegate extends CSSMathValue {
    constructor(v) {
      super("negate");
      this.value = numberish(v);
      this._type = this.value.type();
    }
    toString() {
      return "calc(-1 * " + this.value + ")";
    }
  }
  class CSSMathInvert extends CSSMathValue {
    constructor(v) {
      super("invert");
      this.value = numberish(v);
      this._type = this.value.type();
      for (const key of Object.keys(this._type)) if (key !== "percentHint") this._type[key] *= -1;
    }
    toString() {
      return "calc(1 / " + this.value + ")";
    }
  }
  class CSSMathClamp extends CSSMathValue {
    constructor(lower, value, upper) {
      super("clamp");
      [this.lower, this.value, this.upper] = [lower, value, upper].map(numberish);
      this._type = addTypes([this.lower, this.value, this.upper]);
    }
    toString() {
      return "clamp(" + [this.lower, this.value, this.upper].join(", ") + ")";
    }
  }
  // Property maps retain a typed numeric expression when the engine's
  // serialized CSSOM would lose its unit or an out-of-range calc() wrapper.
  // Always compare with the live declaration before using the expression.
  const remembered = new WeakMap(), subjects = new WeakMap();
  const shorthands = new Set(("background border border-color border-width border-style " +
    "border-radius margin padding inset font animation transition flex flex-flow columns outline " +
    "text-decoration list-style grid grid-template grid-area grid-column grid-row gap place-items " +
    "place-content place-self overflow mask grid-gap grid-column-gap grid-row-gap scroll-margin " +
    "scroll-margin-block scroll-margin-inline scroll-padding scroll-padding-inline scroll-padding-block " +
    "font-variant font-synthesis").split(" "));
  const gridLine = /^grid-(?:row|column)-(?:start|end)$/;
  const integral = /^(?:column-count|orphans|widows|order|z-index)$/;
  const wide = /^(initial|unset|inherit|revert|revert-layer)$/i;
  function opaque(key, text) {
    const value = Object.create(CSSStyleValue.prototype);
    declarations.set(value,{text,key});
    return value;
  }
  function reify(key, text, computed = false) {
    if (key.startsWith("--") || /\bvar\(/i.test(text)) return unparsed(text);
    if (wide.test(text)) return new CSSKeywordValue(text);
    if (shorthands.has(key) || key === "font-family" ||
        (computed && /^(?:border-image-repeat|column-rule-(?:width|style))$/.test(key)) ||
        (key === "transition-property" && text !== "none") ||
        ((key === "will-change" || gridLine.test(key)) && text !== "auto"))
      return opaque(key, text);
    if (!computed && key.endsWith("-timing-function")) {
      if (text === "steps(1, start)") return new CSSKeywordValue("step-start");
      if (text === "steps(1)") return new CSSKeywordValue("step-end");
    }
    if (key === "background-size" || key === "mask-size")
      text=text.replace(/^(\S+)\s+auto$/i,"$1");
    if ((key === "color" || key.endsWith("-color")) && !/^currentcolor$/i.test(text))
      return opaque(key,text);
    if (/^(?:calc|min|max|clamp)\(/i.test(text)) {
      try {
        return parseMath(text);
      } catch {}
    }
    if (/^url\(/i.test(text) && /^(background-image|mask-image|list-style-image|border-image-source|shape-outside)$/.test(key)) {
      const image = Object.create(CSSImageValue.prototype);
      declarations.set(image, { text, key });
      return image;
    }
    if (key === "transform" && text !== "none") {
      try {
        return CSSTransformValue.fromText(text);
      } catch {}
    }
    const num = literal(text);
    if (num) return num;
    if (/^-?[_a-z][\w-]*$/i.test(text)) return new CSSKeywordValue(text);
    return opaque(key,text);
  }
  function reifyAll(key, text, computed = false) {
    if (!text) return [];
    return (multiple.has(key) ? split(text, ",") : [text]).map((v) => reify(key, v, computed));
  }
  class StylePropertyMapReadOnly {
    constructor(key, style) {
      if (key !== token) throw new TypeError("Illegal constructor");
      Object.defineProperty(this, "_style", { value: style });
    }
    get(name) {
      return this.getAll(name)[0];
    }
    getAll(name) {
      const key = property(name);
      const subject = subjects.get(this);
      const current = subject ? computedProperty(subject,key) : this._style.getPropertyValue(key);
      const typed = remembered.get(this)?.get(key);
      if (typed && current === typed.css) {
        if (typed.math) return [parseMath(typed.math)];
        return typed.items.map(item=>item.sum
          ? new CSSMathSum(new CSSUnitValue(item.value,item.unit))
          : new CSSUnitValue(item.value,item.unit));
      }
      return reifyAll(key, current, !!subject);
    }
    has(name) {
      return this.getAll(name).length > 0;
    }
    get size() {
      return this._style.length;
    }
    *entries() {
      const names = [];
      for (let i = 0; i < this._style.length; i++) names.push(this._style.item(i));
      names.sort((a, b) => {
        const rank = (x) => (x.startsWith("--") ? 2 : x.startsWith("-") ? 1 : 0);
        return rank(a) - rank(b) || (a < b ? -1 : a > b ? 1 : 0);
      });
      for (const key of names) yield [key, this.getAll(key)];
    }
    *keys() {
      for (const [key] of this.entries()) yield key;
    }
    *values() {
      for (const [, values] of this.entries()) yield values;
    }
    [Symbol.iterator]() {
      return this.entries();
    }
    forEach(fn, receiver) {
      for (const [key, values] of this.entries()) fn.call(receiver, values, key, this);
    }
  }
  class StylePropertyMap extends StylePropertyMapReadOnly {
    set(name, ...values) {
      const key = property(name);
      if (!values.length || (values.length > 1 && !multiple.has(key)))
        throw new TypeError("Invalid value count");
      const items=[];
      const texts = values.map((value) => {
        const record = declarations.get(value);
        if (record && record.key !== key) throw new TypeError("Different property");
        if (
          key.startsWith("--") &&
          value instanceof CSSStyleValue &&
          !(value instanceof CSSUnparsedValue)
        )
          throw new TypeError("Expected an unparsed value");
        if (
          value instanceof CSSUnitValue &&
          value.unit === "number" &&
          value.value === 0 &&
          !CSS.supports(key, "1") &&
          CSS.supports(key, "1px")
        )
          throw new TypeError("Expected a dimension");
        if (value instanceof CSSNumericValue && (gridLine.test(key) ||
            (key === "shape-image-threshold" && value.type().percent)))
          throw new TypeError("Numeric type does not match this property");
        let text=String(value);
        if (shorthands.has(key) && value instanceof CSSStyleValue && !record &&
            !(value instanceof CSSUnparsedValue) && !wide.test(text))
          throw new TypeError("Shorthands require an unparsed or property-specific value");
        if (value instanceof CSSUnitValue) {
          let sum=false;
          if (!CSS.supports(key,text) && CSS.supports(key,"calc("+text+")")) {
            text="calc("+text+")";
            sum=true;
          }
          items.push({value:value.value,unit:value.unit,sum});
        }
        return text;
      });
      const text = texts.join(", ");
      if (!text || !CSS.supports(key, text)) throw new TypeError("Invalid property value");
      this._style.setProperty(key, text);
      if (!remembered.has(this)) remembered.set(this,new Map());
      const cache=remembered.get(this);
      const css=this._style.getPropertyValue(key);
      if (css && integral.test(key) && values[0] instanceof CSSMathSum)
        cache.set(key, {css, math:text});
      else if (items.length===values.length && css && items.some(item=>item.sum||item.unit==="percent"))
        cache.set(key,{css,items});
      else cache.delete(key);
    }
    append(name, ...values) {
      const key = property(name);
      if (!values.length) return;
      if (!multiple.has(key)) throw new TypeError("Not list-valued");
      const prior = this._style.getPropertyValue(key);
      this.set(key, ...(prior ? [prior] : []), ...values);
    }
    delete(name) {
      const key=property(name);
      remembered.get(this)?.delete(key);
      this._style.removeProperty(key);
    }
    clear() {
      remembered.delete(this);
      this._style.cssText = "";
    }
  }
  const colorChannels = new WeakMap();
  function channel(value, kind) {
    if (typeof value === "number")
      return kind === "angle" ? new CSSUnitValue(value, "deg") : new CSSUnitValue(value * 100, "percent");
    if (typeof value === "string") value = new CSSKeywordValue(value);
    if (value instanceof CSSKeywordValue && value.value.toLowerCase() === "none") return value;
    if (value instanceof CSSNumericValue) {
      const dimensions = value.type(), names = Object.keys(dimensions);
      const unit = kind === "angle" ? "angle" : "percent";
      if (names.length === 1 && dimensions[unit] === 1) return value;
      if (kind === "rgb" && !names.length) return value;
    }
    throw new TypeError("Invalid channel dimension");
  }
  class CSSColorValue extends CSSStyleValue {
    constructor() {
      super();
      if (new.target === CSSColorValue) throw new TypeError("Illegal constructor");
      colorChannels.set(this, Object.create(null));
    }
  }
  class CSSRGB extends CSSColorValue {
    constructor(r, g, b, alpha=1) {
      super();
      this.r=r;this.g=g;this.b=b;this.alpha=alpha;
    }
    toString(){return "rgb("+this.r+" "+this.g+" "+this.b+" / "+this.alpha+")";}
  }
  class CSSHSL extends CSSColorValue {
    constructor(h, s, l, alpha=1) {
      super();
      this.h=h;this.s=s;this.l=l;this.alpha=alpha;
    }
    toString(){return "hsl("+this.h+" "+this.s+" "+this.l+" / "+this.alpha+")";}
  }
  class CSSHWB extends CSSColorValue {
    constructor(h, w, b, alpha=1) {
      super();
      this.h=h;this.w=w;this.b=b;this.alpha=alpha;
    }
    toString(){return "hwb("+this.h+" "+this.w+" "+this.b+" / "+this.alpha+")";}
  }
  for (const [ctor, fields] of [[CSSRGB,"rgb"],[CSSHSL,"hsl"],[CSSHWB,"hwb"]]) {
    for(const name of [...fields,"alpha"]) {
      const kind=name==="alpha"?"percent":ctor===CSSRGB?"rgb":name==="h"?"angle":"percent";
      Object.defineProperty(ctor.prototype,name,{
        configurable:true,enumerable:true,
        get(){return colorChannels.get(this)[name];},
        set(v){colorChannels.get(this)[name]=channel(v,kind);}
      });
    }
  }

  const inlineMaps = new WeakMap(),
    computedMaps = new WeakMap();
  const api = {
    CSSStyleValue,
    CSSImageValue,
    CSSColorValue,
    CSSRGB,
    CSSHSL,
    CSSHWB,
    CSSVariableReferenceValue,
    CSSUnparsedValue,
    CSSKeywordValue,
    CSSNumericValue,
    CSSUnitValue,
    CSSNumericArray,
    CSSMathValue,
    CSSMathSum,
    CSSMathProduct,
    CSSMathNegate,
    CSSMathInvert,
    CSSMathMin,
    CSSMathMax,
    CSSMathClamp,
    StylePropertyMap,
    StylePropertyMapReadOnly,
  };
  for (const [name, ctor] of Object.entries(api))
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, configurable: true });
  api.inline = function () {
    if (!this?.style) throw new TypeError("Expected a styled element");
    if (!inlineMaps.has(this)) inlineMaps.set(this, new StylePropertyMap(token, this.style));
    return inlineMaps.get(this);
  };
  api.computed = function () {
    if (!computedMaps.has(this)) {
      const map=new StylePropertyMapReadOnly(token,getComputedStyle(this));
      subjects.set(map,this);
      computedMaps.set(this,map);
    }
    return computedMaps.get(this);
  };
  return api;
});
