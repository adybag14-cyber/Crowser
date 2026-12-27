// CSS transform components retain typed lengths until an absolute matrix
// is requested. A percentage or relative length needs a layout context.
(core) => {
  "use strict";
  const { CSSStyleValue, CSSNumericValue, CSSUnitValue, CSSKeywordValue } = core;
  function dimension(x, expected, percent = false) {
    if (!(x instanceof CSSNumericValue)) throw new TypeError("Expected CSS numeric value");
    const type = x.type();
    if (
      (type[expected] === 1 &&
        Object.keys(type).every((k) => k === expected || (percent && k === "percentHint"))) ||
      (percent && type.percent === 1 && Object.keys(type).length === 1)
    )
      return x;
    throw new TypeError("Incorrect dimension");
  }
  const number = (x) => {
    const n = x instanceof CSSNumericValue ? x : new CSSUnitValue(x, "number");
    if (Object.keys(n.type()).length) throw new TypeError("Expected a number");
    return n;
  };
  const angle = (x) => dimension(x, "angle"),
    length = (x) => dimension(x, "length"),
    xy = (x) => dimension(x, "length", true);
  const degrees = (x) => x.to("deg").value,
    pixels = (x) => x.to("px").value,
    scalar = (x) => x.to("number").value;
  const plain = (m) => new DOMMatrix([m.a, m.b, m.c, m.d, m.e, m.f]);
  const field = (prototype, name, check) => {
    const key = Symbol(name);
    Object.defineProperty(prototype, name, {
      enumerable: true,
      configurable: true,
      get() {
        return this[key];
      },
      set(v) {
        this[key] = check(v);
      },
    });
  };
  class CSSTransformComponent {
    constructor(flat) {
      if (new.target === CSSTransformComponent) throw new TypeError("Illegal constructor");
      this._flat = flat;
    }
    get is2D() {
      return this._flat;
    }
    set is2D(value) {
      this._flat = !!value;
    }
  }
  class CSSTranslate extends CSSTransformComponent {
    constructor(x, y, z) {
      super(z === undefined);
      this.x = x;
      this.y = y;
      this.z = z === undefined ? new CSSUnitValue(0, "px") : z;
    }
    toMatrix() {
      return new DOMMatrix().translateSelf(
        pixels(this.x),
        pixels(this.y),
        this.is2D ? 0 : pixels(this.z),
      );
    }
    toString() {
      return this.is2D
        ? "translate(" + this.x + ", " + this.y + ")"
        : "translate3d(" + [this.x, this.y, this.z].join(", ") + ")";
    }
  }
  field(CSSTranslate.prototype, "x", xy);
  field(CSSTranslate.prototype, "y", xy);
  field(CSSTranslate.prototype, "z", length);
  class CSSScale extends CSSTransformComponent {
    constructor(x, y, z) {
      super(z === undefined);
      this.x = x;
      this.y = y;
      this.z = z === undefined ? 1 : z;
    }
    toMatrix() {
      return new DOMMatrix().scaleSelf(
        scalar(this.x),
        scalar(this.y),
        this.is2D ? 1 : scalar(this.z),
      );
    }
    toString() {
      return this.is2D
        ? "scale(" + this.x + ", " + this.y + ")"
        : "scale3d(" + [this.x, this.y, this.z].join(", ") + ")";
    }
  }
  class CSSRotate extends CSSTransformComponent {
    constructor(...args) {
      super(args.length === 1);
      if (args.length === 1) args = [0, 0, 1, args[0]];
      if (args.length < 4) throw new TypeError("Expected an angle or an axis and angle");
      [this.x, this.y, this.z, this.angle] = args;
    }
    toMatrix() {
      return this.is2D
        ? new DOMMatrix().rotateSelf(degrees(this.angle))
        : new DOMMatrix().rotateAxisAngleSelf(
            scalar(this.x),
            scalar(this.y),
            scalar(this.z),
            degrees(this.angle),
          );
    }
    toString() {
      return this.is2D
        ? "rotate(" + this.angle + ")"
        : "rotate3d(" + [this.x, this.y, this.z, this.angle].join(", ") + ")";
    }
  }
  for (const axis of ["x", "y", "z"]) {
    field(CSSRotate.prototype, axis, number);
    field(CSSScale.prototype, axis, number);
  }
  field(CSSRotate.prototype, "angle", angle);
  class CSSSkew extends CSSTransformComponent {
    constructor(ax, ay) {
      super(true);
      this.ax = ax;
      this.ay = ay;
    }
    toMatrix() {
      return new DOMMatrix([
        1,
        Math.tan(this.ay.to("rad").value),
        Math.tan(this.ax.to("rad").value),
        1,
        0,
        0,
      ]);
    }
    toString() {
      return "skew(" + this.ax + ", " + this.ay + ")";
    }
  }
  field(CSSSkew.prototype, "ax", angle);
  field(CSSSkew.prototype, "ay", angle);
  class CSSSkewX extends CSSTransformComponent {
    constructor(ax) {
      super(true);
      this.ax = ax;
    }
    toMatrix() {
      return new DOMMatrix().skewXSelf(degrees(this.ax));
    }
    toString() {
      return "skewX(" + this.ax + ")";
    }
  }
  class CSSSkewY extends CSSTransformComponent {
    constructor(ay) {
      super(true);
      this.ay = ay;
    }
    toMatrix() {
      return new DOMMatrix().skewYSelf(degrees(this.ay));
    }
    toString() {
      return "skewY(" + this.ay + ")";
    }
  }
  field(CSSSkewX.prototype, "ax", angle);
  field(CSSSkewY.prototype, "ay", angle);
  class CSSPerspective extends CSSTransformComponent {
    constructor(value) {
      super(false);
      this.length = value;
    }
    toMatrix() {
      const m = new DOMMatrix();
      if (this.length instanceof CSSKeywordValue) return m;
      const distance = pixels(this.length);
      if (distance < 0) throw new TypeError("Negative perspective");
      m.m34 = -1 / distance;
      return m;
    }
    toString() {
      return "perspective(" + this.length + ")";
    }
  }
  field(CSSPerspective.prototype, "length", (v) => {
    if (typeof v === "string") v = new CSSKeywordValue(v);
    if (v instanceof CSSKeywordValue && v.value.toLowerCase() === "none") return v;
    return length(v);
  });
  for (const ctor of [CSSSkew, CSSSkewX, CSSSkewY, CSSPerspective]) {
    Object.defineProperty(ctor.prototype, "is2D", {
      enumerable: true,
      configurable: true,
      get() {
        return ctor !== CSSPerspective;
      },
      set(_) {},
    });
  }
  class CSSMatrixComponent extends CSSTransformComponent {
    constructor(matrix, options = {}) {
      if (!(matrix instanceof DOMMatrixReadOnly)) throw new TypeError("Expected a matrix");
      super(options.is2D === undefined ? matrix.is2D : !!options.is2D);
      this.matrix = DOMMatrix.fromMatrix(matrix);
    }
    toMatrix() {
      return this.is2D ? plain(this.matrix) : DOMMatrix.fromMatrix(this.matrix);
    }
    toString() {
      return this.toMatrix().toString();
    }
  }
  field(CSSMatrixComponent.prototype, "matrix", (m) => {
    if (!(m instanceof DOMMatrix)) throw new TypeError("Expected a mutable matrix");
    return m;
  });
  class CSSTransformValue extends CSSStyleValue {
    constructor(values) {
      super();
      const items = Array.from(values);
      if (!items.length || !items.every((x) => x instanceof CSSTransformComponent))
        throw new TypeError("Expected one or more transform components");
      Object.defineProperty(this, "_items", { value: items });
      return new Proxy(this, {
        get(obj, key, receiver) {
          if (typeof key === "string" && /^(0|[1-9]\d*)$/.test(key)) return items[+key];
          return Reflect.get(obj, key, receiver);
        },
        has(obj, index) {
          if (typeof index === "string" && /^(0|[1-9]\d*)$/.test(index)) return +index < items.length;
          return Reflect.has(obj, index);
        },
        ownKeys(obj) {
          return items.map((_, i)=>String(i)).concat(Reflect.ownKeys(obj));
        },
        getOwnPropertyDescriptor(obj, index) {
          if (typeof index === "string" && /^(0|[1-9]\d*)$/.test(index) && +index < items.length)
            return {value:items[+index], enumerable:true, writable:true, configurable:true};
          return Reflect.getOwnPropertyDescriptor(obj, index);
        },
        set(obj, key, value, receiver) {
          if (typeof key === "string" && /^(0|[1-9]\d*)$/.test(key)) {
            if (!(value instanceof CSSTransformComponent))
              throw new TypeError("Expected transform component");
            if (+key > items.length) throw new RangeError("Transform index out of bounds");
            items[+key] = value;
            return true;
          }
          return Reflect.set(obj, key, value, receiver);
        },
      });
    }
    get is2D() {
      return this._items.every((v) => v.is2D);
    }
    get length() {
      return this._items.length;
    }
    toMatrix() {
      return this._items.reduce((a, b) => a.multiplySelf(b.toMatrix()), new DOMMatrix());
    }
    toString() {
      return this._items.join(" ");
    }
    static fromText(text) {
      const values = [];
      const expr = /([a-z][a-z0-9]*)\(([^()]*)\)/gi;
      let end = 0,
        match;
      while ((match = expr.exec(text))) {
        if (text.slice(end, match.index).trim()) throw new TypeError("Invalid transform");
        end = expr.lastIndex;
        const fn = match[1].toLowerCase();
        const a = match[2]
          .trim()
          .split(/\s*,\s*|\s+/)
          .map((x) => CSSNumericValue.parse(x));
        const zero = new CSSUnitValue(0, "px");
        switch (fn) {
          case "translate":
            values.push(new CSSTranslate(a[0], a[1] || zero));
            break;
          case "translatex":
            values.push(new CSSTranslate(a[0], zero));
            break;
          case "translatey":
            values.push(new CSSTranslate(zero, a[0]));
            break;
          case "translatez":
            values.push(new CSSTranslate(zero, zero, a[0]));
            break;
          case "translate3d":
            values.push(new CSSTranslate(...a));
            break;
          case "scale":
            values.push(new CSSScale(a[0], a[1] || a[0]));
            break;
          case "scale3d":
            values.push(new CSSScale(...a));
            break;
          case "scalex":
            values.push(new CSSScale(a[0], 1));
            break;
          case "scaley":
            values.push(new CSSScale(1, a[0]));
            break;
          case "scalez":
            values.push(new CSSScale(1, 1, a[0]));
            break;
          case "rotate":
          case "rotate3d":
            values.push(new CSSRotate(...a));
            break;
          case "rotatex":
            values.push(new CSSRotate(1, 0, 0, a[0]));
            break;
          case "rotatey":
            values.push(new CSSRotate(0, 1, 0, a[0]));
            break;
          case "rotatez":
            values.push(new CSSRotate(0, 0, 1, a[0]));
            break;
          case "skew":
            values.push(new CSSSkew(a[0], a[1] || new CSSUnitValue(0, "deg")));
            break;
          case "skewx":
            values.push(new CSSSkewX(a[0]));
            break;
          case "skewy":
            values.push(new CSSSkewY(a[0]));
            break;
          case "perspective":
            values.push(new CSSPerspective(a[0]));
            break;
          case "matrix":
          case "matrix3d":
            values.push(new CSSMatrixComponent(new DOMMatrix(a.map(scalar))));
            break;
          default:
            throw new TypeError("Unsupported transform");
        }
      }
      if (text.slice(end).trim()) throw new TypeError("Invalid transform");
      return new CSSTransformValue(values);
    }
  }

  for (const key of ["entries", "keys", "values", "forEach", Symbol.iterator]) {
    Object.defineProperty(CSSTransformValue.prototype, key, {
      value:Array.prototype[key], writable:true, configurable:true,
      enumerable:key!==Symbol.iterator
    });
  }
  class CSSPositionValue extends CSSStyleValue {
    constructor(x, y) {
      super();
      this.x = x;
      this.y = y;
    }
    toString() {
      return this.x + " " + this.y;
    }
  }
  field(CSSPositionValue.prototype, "x", xy);
  field(CSSPositionValue.prototype, "y", xy);
  const api = {
    CSSTransformValue,
    CSSTransformComponent,
    CSSTranslate,
    CSSScale,
    CSSRotate,
    CSSSkew,
    CSSSkewX,
    CSSSkewY,
    CSSPerspective,
    CSSMatrixComponent,
    CSSPositionValue,
  };
  for (const [name, ctor] of Object.entries(api))
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, { value: name, configurable: true });
  return api;
};
