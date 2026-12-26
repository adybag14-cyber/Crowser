(extract) => {
  // An opaque record is compared by its identity. A new parse creates
  // a new record, whereas a clone keeps the original record.
  const data = new WeakMap();
  const lookup = (value) => {
    const record = data.get(value);
    if (!record) throw new TypeError("Expected an Origin");
    return record;
  };
  const global = globalThis;
  let globalRecord;
  class Origin {
    constructor() { data.set(this, [null, null]); }
    static from(value) {
      let record = data.get(value);
      if (value === global) record = globalRecord ??= extract(value);
      if (!record) record = extract(value);
      const result = new Origin();
      data.set(result, record);
      return result;
    }
    get opaque() { return lookup(this)[0] === null; }
    isSameOrigin(other) {
      const a = lookup(this), b = lookup(other);
      return a === b || (a[0] !== null && a[0] === b[0]);
    }
    isSameSite(other) {
      const a = lookup(this), b = lookup(other);
      return a === b || (a[1] !== null && a[1] === b[1]);
    }
  }
  for (const key of ["opaque", "isSameOrigin", "isSameSite"]) {
    Object.defineProperty(Origin.prototype, key, { enumerable: true });
  }
  Object.defineProperty(Origin, "from", { enumerable: true });
  Object.defineProperty(Origin.prototype, Symbol.toStringTag, { value: "Origin", configurable: true });
  return Origin;
};
