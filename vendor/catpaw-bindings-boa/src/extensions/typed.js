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
  const conversionUnit = (name) => {
    const unit = String(name).toLowerCase();
    if (!Object.hasOwn(units, unit)) throw syntax("Unknown CSS unit");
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
  const slots = new WeakMap();
  class CSSKeywordValue extends CSSStyleValue {
    constructor(value) {
      super();
      if (!arguments.length) throw new TypeError("Missing keyword");
      slots.set(this,{});
      this.value = value;
    }
    get value() {
      return slots.get(this).value;
    }
    set value(value) {
      const s = String(value);
      if (!s) throw new TypeError("Empty keyword");
      slots.get(this).value = s;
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
      slots.set(this,{fallback});
      this.variable = variable;
      if (fallback !== null && !(fallback instanceof CSSUnparsedValue))
        throw new TypeError("Invalid fallback");
    }
    get fallback() { return slots.get(this).fallback; }
    set variable(name) {
      name = String(name);
      if (!name.startsWith("--")) throw new TypeError("Expected custom property");
      slots.get(this).variable = name;
    }
    get variable() {
      return slots.get(this).variable;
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
          .reduce((text, part) => {
            // A comment separates adjacent tokens that would otherwise
            // merge into an identifier, dimension or function token.
            const separate = /[\w\u0080-\uFFFF-]$/.test(text) &&
              /^[\w\u0080-\uFFFF(\\-]/.test(part);
            return text + (separate ? "/**/" : "") + part;
          }, "");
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
  // Combine exponent maps. Both operands must resolve percentages
  // against the same dimension, including inside products and inverses.
  function combineTypes(a, b, product) {
    const incompatible = () => { throw new TypeError("Incompatible unit types"); };
    const hint = a.percentHint || b.percentHint;
    if (a.percentHint && b.percentHint && a.percentHint !== b.percentHint) incompatible();
    const apply = (type, key) => {
      if (!key) return type;
      const out = { ...type, percentHint: key };
      out[key] = (out[key] || 0) + (out.percent || 0);
      delete out.percent;
      return out;
    };
    a = apply(a, hint);
    b = apply(b, hint);
    const dimensions = new Set([...Object.keys(a), ...Object.keys(b)]);
    dimensions.delete("percentHint");
    const result = hint ? { percentHint: hint } : {};
    if (product) {
      for (const key of dimensions) {
        const power = (a[key] || 0) + (b[key] || 0);
        if (power) result[key] = power;
      }
      return result;
    }
    const same = (x, y) => [...dimensions].every(k => (x[k] || 0) === (y[k] || 0));
    if (same(a, b)) return a;
    if (!hint && (a.percent || b.percent)) {
      for (const key of dimensions) {
        if (key === "percent") continue;
        const candidate = apply(a, key);
        if (same(candidate, apply(b, key))) return candidate;
      }
    }
    incompatible();
  }
  const typesOf = (list, product = false) =>
    list.map(v => v.type()).reduce((a, b) => combineTypes(a, b, product));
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
  function parseMath(source, simplify = false) {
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
      if (list.length === 1) return list[0];
      const sum = new CSSMathSum(...list);
      // Declaration maps preserve the author-provided expression tree.
      if (simplify && list.every(v => v instanceof CSSUnitValue)) {
        const unit = canonicalUnit(list[0].unit);
        if (list.every(v => canonicalUnit(v.unit) === unit))
          return new CSSMathSum(sum.to(unit));
      }
      return sum;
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
    if (items[0] instanceof Ctor) items = [...items[0].values, ...items.slice(1)];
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
    return new Ctor(...items);
  }
  const canonical = {
    length: "px", time: "s", frequency: "hz", angle: "deg", resolution: "dppx",
  };
  function canonicalUnit(unit) {
    const info = units[unit];
    return (info.factor && canonical[info.type]) || unit;
  }
  // Reduce a tree to a scalar and a map of unit powers. Relative lengths
  // retain their unit until cancelled, since no layout context is available.
  function magnitude(v) {
    if (v instanceof CSSUnitValue) {
      const unit = canonicalUnit(v.unit);
      return { amount: v.value * (units[v.unit].factor || 1),
        powers: unit === "number" ? {} : { [unit]: 1 } };
    }
    const op = v.operator;
    if (op === "negate" || op === "invert") {
      const item = magnitude(v.value);
      if (op === "negate") item.amount = -item.amount;
      else {
        item.amount = 1 / item.amount;
        for (const u of Object.keys(item.powers)) item.powers[u] *= -1;
      }
      return item;
    }
    const terms = (op === "clamp" ? [v.lower, v.value, v.upper] : [...v.values]).map(magnitude);
    const { powers } = terms[0];
    if (op === "product") {
      for (const term of terms.slice(1)) {
        for (const [unit, power] of Object.entries(term.powers)) {
          powers[unit] = (powers[unit] || 0) + power;
          if (!powers[unit]) delete powers[unit];
        }
      }
      return { amount: terms.reduce((n, t) => n * t.amount, 1), powers };
    }
    const keys = Object.keys(powers);
    if (terms.some(t => Object.keys(t.powers).length !== keys.length ||
        keys.some(k => t.powers[k] !== powers[k]))) throw new TypeError("Incompatible units");
    const numbers = terms.map(t => t.amount);
    const amount = op === "min" ? Math.min(...numbers) :
      op === "max" ? Math.max(...numbers) :
      op === "clamp" ? Math.max(numbers[0], Math.min(numbers[1], numbers[2])) :
      numbers.reduce((n, x) => n + x, 0);
    return { amount, powers };
  }
  function requireNumeric(value) {
    if (!(value instanceof CSSNumericValue) || !slots.has(value))
      throw new TypeError("Illegal invocation");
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
      return parseMath(s, true);
    }
    type() {
      if (this instanceof CSSUnitValue) {
        const t = units[this.unit].type;
        return t ? { [t]: 1 } : {};
      }
      if (this instanceof CSSMathValue && slots.has(this)) return { ...slots.get(this).type };
      throw new TypeError("Illegal invocation");
    }
    add(...args) {
      requireNumeric(this);
      return math(CSSMathSum, [this, ...args.map(numberish)]);
    }
    sub(...args) {
      requireNumeric(this);
      return math(CSSMathSum, [this, ...args.map(numberish).map(negate)]);
    }
    mul(...args) {
      requireNumeric(this);
      return math(CSSMathProduct, [this, ...args.map(numberish)]);
    }
    div(...args) {
      requireNumeric(this);
      return math(CSSMathProduct, [this, ...args.map(numberish).map(invert)]);
    }
    min(...args) {
      requireNumeric(this);
      return math(CSSMathMin, [this, ...args.map(numberish)]);
    }
    max(...args) {
      requireNumeric(this);
      return math(CSSMathMax, [this, ...args.map(numberish)]);
    }
    equals(...values) {
      requireNumeric(this);
      return values
        .map(numberish)
        .every((v) => v.constructor === this.constructor && String(v) === String(this));
    }
    toSum(...names) {
      const units = names.map(conversionUnit);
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
      if (!arguments.length) throw new TypeError("Expected a unit");
      requireNumeric(this);
      unit = conversionUnit(unit);
      const { amount, powers } = magnitude(this);
      const count = Object.keys(powers).length;
      if (unit === "number" ? count !== 0 : count !== 1 || powers[canonicalUnit(unit)] !== 1)
        throw new TypeError("Not a single unit");
      return new CSSUnitValue(amount / (units[unit].factor || 1), unit);
    }
  }
  class CSSUnitValue extends CSSNumericValue {
    constructor(value, unit) {
      super();
      slots.set(this,{value:finite(value),unit:unitName(unit)});
    }
    get value() {
      return slots.get(this).value;
    }
    set value(v) {
      slots.get(this).value = finite(v);
    }
    get unit() {
      return slots.get(this).unit;
    }
    to(name) {
      if (!arguments.length) throw new TypeError("Expected a unit");
      const target = conversionUnit(name),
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
    get length() {return slots.get(this).length;}
    constructor(key=undefined, values) {
      if (key !== token) throw new TypeError("Illegal constructor");
      slots.set(this,{length:values.length});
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
    get operator(){return slots.get(this).operator;}
    constructor(operator=undefined) {
      super();
      if (new.target === CSSMathValue) throw new TypeError("Illegal constructor");
      slots.set(this,{operator});
    }
  }
  function initializeMulti(owner,args) {
    if (!args.length) throw syntax("Expected at least one value");
    const operator=owner.operator, values=args.map(numberish);
    slots.get(owner).values=new CSSNumericArray(token,values);
    slots.get(owner).type = typesOf(values, operator === "product");
  }
  // Only a top-level arithmetic expression needs calc(). A function
  // argument is already a calculation, and subexpressions keep grouping.
  function serializeMath(value, context = "root") {
    if (value instanceof CSSUnitValue) return String(value);
    const op = value.operator;
    const operand = v => serializeMath(v, "operand");
    const argument = v => serializeMath(v, "argument");
    if (op === "min" || op === "max")
      return op + "(" + [...value.values].map(argument).join(", ") + ")";
    if (op === "clamp")
      return "clamp(" + [value.lower, value.value, value.upper].map(argument).join(", ") + ")";
    let expression;
    if (op === "negate") expression = "-" + operand(value.value);
    else if (op === "invert") expression = "1 / " + operand(value.value);
    else {
      expression = [...value.values].map((v, i) => {
        if (!i) return operand(v);
        if (op === "sum" && v instanceof CSSMathNegate) return " - " + operand(v.value);
        if (op === "product" && v instanceof CSSMathInvert) return " / " + operand(v.value);
        return (op === "sum" ? " + " : " * ") + operand(v);
      }).join("");
    }
    if (context === "argument") return expression;
    return (context === "root" ? "calc(" : "(") + expression + ")";
  }
  class CSSMathSum extends CSSMathValue {
    constructor(...args) { super("sum"); initializeMulti(this,args); }
    get values() { return slots.get(this).values; }
    toString() { return serializeMath(this); }
  }
  class CSSMathProduct extends CSSMathValue {
    constructor(...args) { super("product"); initializeMulti(this,args); }
    get values() { return slots.get(this).values; }
    toString() { return serializeMath(this); }
  }
  class CSSMathMin extends CSSMathValue {
    constructor(...args) { super("min"); initializeMulti(this,args); }
    get values() { return slots.get(this).values; }
    toString() { return serializeMath(this); }
  }
  class CSSMathMax extends CSSMathValue {
    constructor(...args) { super("max"); initializeMulti(this,args); }
    get values() { return slots.get(this).values; }
    toString() { return serializeMath(this); }
  }
  class CSSMathNegate extends CSSMathValue {
    get value(){return slots.get(this).value;}
    constructor(v) {
      super("negate");
      slots.get(this).value = numberish(v);
      slots.get(this).type = this.value.type();
    }
    toString() {
      return serializeMath(this);
    }
  }
  class CSSMathInvert extends CSSMathValue {
    get value(){return slots.get(this).value;}
    constructor(v) {
      super("invert");
      slots.get(this).value = numberish(v);
      slots.get(this).type = this.value.type();
      const type = slots.get(this).type;
      for (const key of Object.keys(type)) if (key !== "percentHint") type[key] *= -1;
    }
    toString() {
      return serializeMath(this);
    }
  }
  class CSSMathClamp extends CSSMathValue {
    get lower(){return slots.get(this).lower;}
    get value(){return slots.get(this).value;}
    get upper(){return slots.get(this).upper;}
    constructor(lower, value, upper) {
      super("clamp");
      const data=slots.get(this);
      [data.lower, data.value, data.upper] = [lower, value, upper].map(numberish);
      data.type = typesOf([this.lower, this.value, this.upper]);
    }
    toString() {
      return serializeMath(this);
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
    constructor(key=undefined, style) {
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
    forEach(fn, receiver=undefined) {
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
            /^border-(block|inline)(-(start|end))?$/.test(key) ||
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
  // Web IDL operations and attributes are enumerable. Apply descriptors
  // only when a realm first requests the corresponding group of interfaces.
  function expose(group) {
    for (const [name, ctor] of Object.entries(group)) {
      Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, configurable: true });
      for(const key of Object.getOwnPropertyNames(ctor.prototype)) {
        if(key!=="constructor")Object.defineProperty(ctor.prototype,key,{enumerable:true});
      }
      for(const key of ["parse","parseAll"]) {
        if(Object.hasOwn(ctor,key))Object.defineProperty(ctor,key,{enumerable:true});
      }
    }
    return group;
  }
  expose(api);
  Object.defineProperty(StylePropertyMapReadOnly.prototype,Symbol.iterator,
    {value:StylePropertyMapReadOnly.prototype.entries,configurable:true,writable:true});
  api.exposeTransforms = group => {
    const base=group.CSSTransformComponent.prototype;
    for(const key of ["toMatrix","toString"]) {
      Object.defineProperty(base,key,{configurable:true,writable:true,value:{
        [key]() {
          if(!(this instanceof group.CSSTransformComponent))throw new TypeError("Illegal invocation");
          const method=this[key];
          if(method===base[key])throw new TypeError("Illegal invocation");
          return method.call(this);
        }
      }[key]});
    }
    for(const [name,len] of Object.entries({CSSTransformComponent:0,CSSTranslate:2,CSSScale:2,CSSRotate:1}))
      Object.defineProperty(group[name],"length",{value:len,configurable:true});
    for(const ctor of Object.values(group)){
      for(const key of Object.getOwnPropertyNames(ctor.prototype)){
        const desc=Object.getOwnPropertyDescriptor(ctor.prototype,key);
        if(!desc.get)continue;
        const check=self=>{
          if(!ctor.prototype.isPrototypeOf(self))throw new TypeError("Illegal invocation");
        };
        const accessors=Object.getOwnPropertyDescriptor({
          get [key](){check(this);return desc.get.call(this);},
          set [key](value){check(this);desc.set.call(this,value);}
        },key);
        if(!desc.set)accessors.set=undefined;
        Object.defineProperty(ctor.prototype,key,accessors);
      }
    }
    return expose(group);
  };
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
