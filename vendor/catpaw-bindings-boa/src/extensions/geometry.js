// Column-major homogeneous transforms. DOMMatrix and DOMMatrixReadOnly share
// the same storage representation, with setters only on the mutable prototype.
((worker) => {
  "use strict";
  const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const affine = [0, 1, 4, 5, 12, 13];
  const aliases = ["a", "b", "c", "d", "e", "f"];
  const names = identity.map((_, i) => "m" + (1 + (i >> 2)) + (1 + (i & 3)));
  const rad = Math.PI / 180;
  const storage = new WeakMap();
  const data = (matrix) => {
    if (!storage.has(matrix)) throw new TypeError("Expected a matrix");
    return storage.get(matrix);
  };
  const assign = (target, m, flat) => {
    storage.set(target, { m, flat });
    return target;
  };
  function dictionary(input) {
    if(input==null)return {};
    if(typeof input!=="object" && typeof input!=="function")throw new TypeError("Expected a dictionary");
    return input;
  }
  function read(init) {
    init=dictionary(init);
    if (storage.has(init)) {
      const { m, flat } = data(init);
      return { m: m.slice(), flat };
    }
    const m = names.map((name, i) => (init[name] === undefined ? identity[i] : +init[name]));
    aliases.forEach((name, i) => {
      const pos = affine[i];
      if (init[name] === undefined) return;
      const n = +init[name];
      if (
        init[names[pos]] !== undefined &&
        m[pos] !== n &&
        !(Number.isNaN(n) && Number.isNaN(m[pos]))
      )
        throw new TypeError("Conflicting matrix members");
      m[pos] = n;
    });
    const planar = m.every((n, i) => n === identity[i] || affine.includes(i));
    if (init.is2D && !planar) throw new TypeError("Invalid 2D matrix");
    return { m, flat: init.is2D === undefined ? planar : !!init.is2D };
  }
  function product(a, b) {
    const out = new Array(16);
    for (let c = 0; c < 16; c += 4)
      for (let r = 0; r < 4; r++)
        out[c + r] = a[r] * b[c] + a[r + 4] * b[c + 1] + a[r + 8] * b[c + 2] + a[r + 12] * b[c + 3];
    return out;
  }
  const post = (obj, other, flat) => {
    const a = data(obj);
    return assign(obj, product(a.m, other), a.flat && flat);
  };
  const copy = (a) => DOMMatrix.fromMatrix(a);
  function parse(value) {
    if(worker)throw new TypeError("CSS transform strings require a window");
    const text = value.replace(/\/\*[\s\S]*?\*\//g," ").trim();
    if (value==="" || text.toLowerCase() === "none") return read({});
    const expr = /([a-z][a-z0-9]*)\(((?:[^()]|\([^()]*\))*)\)/gi;
    let end = 0,
      match;
    const target = new DOMMatrix();
    const fail = () => {
      throw new DOMException("Invalid transform", "SyntaxError");
    };
    while ((match = expr.exec(text))) {
      if (text.slice(end, match.index).trim()) fail();
      end = expr.lastIndex;
      const fn = match[1].toLowerCase(),
        args = match[2].trim().split(/\s*,\s*/);
      const num = (index, unit) => {
        const token = args[index];
        if (token === undefined) fail();
        if (unit && +token !== 0) {
          try {
            return CSSNumericValue.parse(token).to(unit).value;
          } catch {
            fail();
          }
        }
        const n = +token;
        if (!token || !Number.isFinite(n)) fail();
        return n;
      };
      const length = (i) => num(i, "px"),
        angle = (i) => num(i, "deg");
      const count = (min, max = min) => {
        if (args.length < min || args.length > max) fail();
      };
      switch (fn) {
        case "matrix":
        case "matrix3d":
          count(fn === "matrix" ? 6 : 16);
          target.multiplySelf(new DOMMatrix(args.map((_, i) => num(i))));
          break;
        case "translate":
          count(1, 2);
          target.translateSelf(length(0), args.length === 1 ? 0 : length(1));
          break;
        case "translate3d":
          count(3);
          target.translateSelf(length(0), length(1), length(2));
          break;
        case "translatex":
          count(1);
          target.translateSelf(length(0));
          break;
        case "translatey":
          count(1);
          target.translateSelf(0, length(0));
          break;
        case "translatez":
          count(1);
          target.translateSelf(0, 0, length(0));
          break;
        case "scale":
          count(1, 2);
          target.scaleSelf(num(0), args.length === 1 ? num(0) : num(1));
          break;
        case "scale3d":
          count(3);
          target.scaleSelf(num(0), num(1), num(2));
          break;
        case "scalex":
          count(1);
          target.scaleSelf(num(0), 1);
          break;
        case "scaley":
          count(1);
          target.scaleSelf(1, num(0));
          break;
        case "scalez":
          count(1);
          target.scaleSelf(1, 1, num(0));
          break;
        case "rotate":
        case "rotatez":
          count(1);
          target.rotateSelf(angle(0));
          break;
        case "rotatex":
          count(1);
          target.rotateSelf(angle(0), 0, 0);
          break;
        case "rotatey":
          count(1);
          target.rotateSelf(0, angle(0), 0);
          break;
        case "rotate3d":
          count(4);
          target.rotateAxisAngleSelf(num(0), num(1), num(2), angle(3));
          break;
        case "skewx":
          count(1);
          target.skewXSelf(angle(0));
          break;
        case "skewy":
          count(1);
          target.skewYSelf(angle(0));
          break;
        case "skew":
          count(1, 2);
          target.multiplySelf({
            b: args.length > 1 ? Math.tan(angle(1) * rad) : 0,
            c: Math.tan(angle(0) * rad),
          });
          break;
        case "perspective":
          count(1);
          target.multiplySelf({ m34: -1 / Math.max(1, length(0)) });
          break;
        default:
          fail();
      }
      if (fn.endsWith("3d") || /^(translatez|scalez|rotate[xyz]|perspective)$/.test(fn))
        data(target).flat = false;
    }
    if (!end || text.slice(end).trim()) fail();
    return read(target);
  }
  class DOMMatrixReadOnly {
    constructor(init=undefined) {
      if (init === undefined) assign(this, identity.slice(), true);
      else if (init===null || (typeof init!=="object" && typeof init!=="function") ||
          init[Symbol.iterator]==null) {
        if(typeof init==="symbol")throw new TypeError("Cannot convert a symbol to a string");
        const { m, flat } = parse(String(init));
        assign(this, m, flat);
      } else {
        const values = Array.from(init, Number);
        if (values.length === 16) assign(this, values, false);
        else if (values.length === 6) {
          const m = identity.slice();
          affine.forEach((idx, i) => (m[idx] = values[i]));
          assign(this, m, true);
        } else throw new TypeError("Expected 6 or 16 numbers");
      }
    }
    static fromMatrix(init = {}) {
      const { m, flat } = read(init);
      return assign(new this(), m, flat);
    }
    static fromFloat32Array(array) {
      if (!(array instanceof Float32Array)) throw new TypeError("Expected Float32Array");
      return new this(array);
    }
    static fromFloat64Array(array) {
      if (!(array instanceof Float64Array)) throw new TypeError("Expected Float64Array");
      return new this(array);
    }
    get is2D() {
      return data(this).flat;
    }
    get isIdentity() {
      return data(this).m.every((n, i) => n === identity[i]);
    }
    multiply(other = {}) {
      return copy(this).multiplySelf(other);
    }
    translate(...args) {
      return copy(this).translateSelf(...args);
    }
    scale(...args) {
      return copy(this).scaleSelf(...args);
    }
    scale3d(...args) {
      return copy(this).scale3dSelf(...args);
    }
    scaleNonUniform(x = 1, y = 1) {
      return this.scale(x, y);
    }
    rotate(...args) {
      return copy(this).rotateSelf(...args);
    }
    rotateFromVector(...args) {
      return copy(this).rotateFromVectorSelf(...args);
    }
    rotateAxisAngle(...args) {
      return copy(this).rotateAxisAngleSelf(...args);
    }
    skewX(angle = 0) {
      return copy(this).skewXSelf(angle);
    }
    skewY(angle = 0) {
      return copy(this).skewYSelf(angle);
    }
    flipX() {
      return this.scale(-1, 1);
    }
    flipY() {
      return this.scale(1, -1);
    }
    inverse() {
      return copy(this).invertSelf();
    }
    transformPoint({ x = 0, y = 0, z = 0, w = 1 } = {}) {
      const { m } = data(this);
      return new DOMPoint(
        ...[0, 1, 2, 3].map((i) => m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i] * w),
      );
    }
    toFloat32Array() {
      return new Float32Array(data(this).m);
    }
    toFloat64Array() {
      return new Float64Array(data(this).m);
    }
    toString() {
      const { m, flat } = data(this);
      if (!m.every(Number.isFinite))
        throw new DOMException("Non-finite matrix", "InvalidStateError");
      return flat
        ? "matrix(" + affine.map((i) => m[i]).join(", ") + ")"
        : "matrix3d(" + m.join(", ") + ")";
    }
    toJSON() {
      const result = {};
      for (const key of [...aliases, ...names, "is2D", "isIdentity"]) result[key] = this[key];
      return result;
    }
  }
  class DOMMatrix extends DOMMatrixReadOnly {
    multiplySelf(other = {}) {
      const { m, flat } = read(other);
      return post(this, m, flat);
    }
    preMultiplySelf(other = {}) {
      const a = read(other),
        b = data(this);
      return assign(this, product(a.m, b.m), a.flat && b.flat);
    }
    translateSelf(x = 0, y = 0, z = 0) {
      const m = identity.slice();
      m[12] = +x;
      m[13] = +y;
      m[14] = +z;
      return post(this, m, !+z);
    }
    scaleSelf(x = 1, y = x, z = 1, ox = 0, oy = 0, oz = 0) {
      const m = identity.slice();
      m[0] = +x;
      m[5] = +y;
      m[10] = +z;
      this.translateSelf(ox, oy, oz);
      return post(this, m, +z === 1).translateSelf(-ox, -oy, -oz);
    }
    scale3dSelf(s = 1, x = 0, y = 0, z = 0) {
      return this.scaleSelf(s, s, s, x, y, z);
    }
    rotateSelf(x = 0, y, z) {
      if (y === undefined && z === undefined) {
        z = x;
        x = 0;
      }
      if (z !== undefined && +z) this.rotateAxisAngleSelf(0, 0, 1, z);
      if (y !== undefined && +y) this.rotateAxisAngleSelf(0, 1, 0, y);
      if (+x) this.rotateAxisAngleSelf(1, 0, 0, x);
      return this;
    }
    rotateAxisAngleSelf(x = 0, y = 0, z = 0, angle = 0) {
      const norm = Math.hypot(x, y, z);
      if (!norm) return this;
      x /= norm;
      y /= norm;
      z /= norm;
      const s = Math.sin(angle * rad),
        c = Math.cos(angle * rad),
        t = 1 - c;
      return post(
        this,
        [
          x * x * t + c,
          y * x * t + z * s,
          z * x * t - y * s,
          0,
          x * y * t - z * s,
          y * y * t + c,
          z * y * t + x * s,
          0,
          x * z * t + y * s,
          y * z * t - x * s,
          !x && !y ? 1 : z * z * t + c,
          0,
          0,
          0,
          0,
          1,
        ],
        !x && !y,
      );
    }
    rotateFromVectorSelf(x = 0, y = 0) {
      return this.rotateSelf(Math.atan2(y, x) / rad);
    }
    skewXSelf(angle = 0) {
      return this.multiplySelf({ c: Math.tan(angle * rad) });
    }
    skewYSelf(angle = 0) {
      return this.multiplySelf({ b: Math.tan(angle * rad) });
    }
    invertSelf() {
      const { m, flat } = data(this);
      // For an affine transform the inverse rows are cross products
      // of the linear columns. Compute the translation from the same
      // cofactors before scaling, with no epsilon or rounding of results.
      if(m[3]===0 && m[7]===0 && m[11]===0 && m[15]===1) {
        const cofactor=(a,b)=>[
          m[a+1]*m[b+2]-m[a+2]*m[b+1],
          m[a+2]*m[b]-m[a]*m[b+2],
          m[a]*m[b+1]-m[a+1]*m[b]
        ];
        const dot=(a,col)=>a[0]*m[col]+a[1]*m[col+1]+a[2]*m[col+2];
        const x=cofactor(4,8),y=cofactor(8,0),z=cofactor(0,4);
        const factor=1/dot(x,0);
        if(Number.isFinite(factor) && factor!==0) {
          const result=identity.slice();
          for(let r=0;r<(flat?2:3);++r){
            const row=r===0?x:r===1?y:z;
            result[r]=row[0]*factor;
            result[4+r]=row[1]*factor;
            if(!flat)result[8+r]=row[2]*factor;
            result[12+r]=-dot(row,12)*factor;
          }
          if(result.every(Number.isFinite))return assign(this,result,flat);
        }
      }
      // General projective transforms and extreme scales use pivoting.
      const rows = [0, 1, 2, 3].map((r) =>
        Array.from({ length: 8 }, (_, i) => (i < 4 ? m[4 * i + r] : Number(i - 4 === r))),
      );
      for (let c = 0; c < 4; c++) {
        let p = c;
        for (let i = c + 1; i < 4; i++) if (Math.abs(rows[i][c]) > Math.abs(rows[p][c])) p = i;
        if (!rows[p][c]) return assign(this, Array(16).fill(NaN), false);
        [rows[c], rows[p]] = [rows[p], rows[c]];
        const scale = rows[c][c];
        for (let j = 0; j < 8; j++) rows[c][j] /= scale;
        for (let i = 0; i < 4; i++)
          if (i !== c) {
            const factor = rows[i][c];
            for (let j = 0; j < 8; j++) rows[i][j] -= rows[c][j] * factor;
          }
      }
      return assign(
        this,
        identity.map((_, i) => rows[i & 3][4 + (i >> 2)]),
        flat,
      );
    }
    setMatrixValue(text) {
      const { m, flat } = parse(String(text));
      return assign(this, m, flat);
    }
  }
  for (const name of [...aliases, ...names]) {
    const i = names.includes(name) ? names.indexOf(name) : affine[aliases.indexOf(name)];
    const descriptor = {
      configurable: true,
      enumerable: true,
      get() {
        return data(this).m[i];
      },
    };
    Object.defineProperty(DOMMatrixReadOnly.prototype, name, descriptor);
    Object.defineProperty(DOMMatrix.prototype, name, {
      ...descriptor,
      set(value) {
        const state = data(this);
        state.m[i] = +value;
        if (!affine.includes(i) && state.m[i] !== identity[i]) state.flat = false;
      },
    });
  }
  const points = new WeakMap();
  class DOMPointReadOnly {
    constructor(x = 0, y = 0, z = 0, w = 1) {
      points.set(this, [+x, +y, +z, +w]);
    }
    static fromPoint(init = {}) {
      const {w=1,x=0,y=0,z=0}=dictionary(init);
      return new this(x, y, z, w);
    }
    matrixTransform(matrix = {}) {
      return DOMMatrix.fromMatrix(matrix).transformPoint(this);
    }
    toJSON() {
      const [x, y, z, w] = points.get(this);
      return { x, y, z, w };
    }
  }
  class DOMPoint extends DOMPointReadOnly {}
  ["x", "y", "z", "w"].forEach((name, i) => {
    const descriptor = {
      configurable: true,
      enumerable: true,
      get() {
        return points.get(this)[i];
      },
    };
    Object.defineProperty(DOMPointReadOnly.prototype, name, descriptor);
    Object.defineProperty(DOMPoint.prototype, name, {
      ...descriptor,
      set(n) {
        points.get(this)[i] = +n;
      },
    });
  });
  const quads=new WeakMap();
  class DOMQuad {
    constructor(p1 = {}, p2 = {}, p3 = {}, p4 = {}) {
      quads.set(this,[p1,p2,p3,p4].map(p=>DOMPoint.fromPoint(p)));
    }
    get p1(){return quads.get(this)[0]}
    get p2(){return quads.get(this)[1]}
    get p3(){return quads.get(this)[2]}
    get p4(){return quads.get(this)[3]}
    static fromRect(init={}) {
      const {height=0,width=0,x=0,y=0}=dictionary(init);
      const r=+x + +width,b=+y + +height;
      return new DOMQuad({x,y},{x:r,y},{x:r,y:b},{x,y:b});
    }
    static fromQuad(init={}) {
      const {p1,p2,p3,p4}=dictionary(init);
      return new DOMQuad(p1,p2,p3,p4);
    }
    getBounds() {
      const ps = [this.p1, this.p2, this.p3, this.p4];
      const xs = ps.map((p) => p.x),
        ys = ps.map((p) => p.y);
      const x = Math.min(...xs),
        y = Math.min(...ys);
      return new DOMRect(x, y, Math.max(...xs) - x, Math.max(...ys) - y);
    }
    toJSON() {
      const { p1, p2, p3, p4 } = this;
      return { p1, p2, p3, p4 };
    }
  }
  if(worker){
    delete DOMMatrixReadOnly.prototype.toString;
    delete DOMMatrix.prototype.setMatrixValue;
  }
  const api = { DOMMatrix, DOMMatrixReadOnly, DOMPoint, DOMPointReadOnly, DOMQuad };
  // Web IDL regular operations and attributes are enumerable. Both
  // mutable and read-only interfaces have their own static factories.
  for(const [name,ctor] of Object.entries(api)){
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for(const key of Object.getOwnPropertyNames(ctor.prototype)){
      if(key==="constructor")continue;
      const desc=Object.getOwnPropertyDescriptor(ctor.prototype,key);
      for(const kind of ["get","set"]){
        if(desc[kind])Object.defineProperty(desc[kind],"name",{value:kind+" "+key});
      }
      Object.defineProperty(ctor.prototype,key,{enumerable:true});
    }
    const factories=name.startsWith("DOMMatrix")?["fromMatrix","fromFloat32Array","fromFloat64Array"]:
      name.startsWith("DOMPoint")?["fromPoint"]:["fromRect","fromQuad"];
    for(const key of factories){
      const method=ctor[key].bind(ctor);
      Object.defineProperty(method,"name",{value:key,configurable:true});
      Object.defineProperty(ctor,key,{value:method,writable:true,enumerable:true,configurable:true});
    }
  }
  // Capture internal values without invoking getters shadowed by authors.
  api.snapshot=object=>{
    if(storage.has(object)){
      const {m,flat}=data(object);
      return flat?affine.map(i=>m[i]):m.slice();
    }
    if(points.has(object))return points.get(object).slice();
    if(quads.has(object))return quads.get(object).flatMap(p=>points.get(p));
    throw new DOMException("Invalid geometry","DataCloneError");
  };
  return api;
})
