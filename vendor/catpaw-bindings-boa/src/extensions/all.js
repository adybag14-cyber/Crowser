// HTMLAllCollection is a legacy caller with indexed and named properties.
// The binding applies the Annex B slot to the browser-created proxy only.
((lookup) => {
  "use strict";
  const receivers = new WeakMap();
  const state = self => {
    const data = receivers.get(self);
    if (!data) throw new TypeError("Illegal invocation");
    return data;
  };
  const index = key => {
    const number = Number(key);
    return number >= 0 && number < 4294967295 && Number.isInteger(number)
      && String(number) === key;
  };
  function resolve(data, value) {
    if (value === undefined) return null;
    if (typeof value === "symbol") throw new TypeError("Expected a string");
    const key = String(value);
    if (index(key)) return Number(key) < data.list.length ? data.list[key] : null;
    return lookup(data.doc, key);
  }
  class HTMLAllCollection {
    constructor() { throw new TypeError("Illegal constructor"); }
    get length() { return state(this).list.length; }
    item(value = undefined) { return resolve(state(this), value); }
    namedItem(value) {
      const data = state(this);
      if (!arguments.length) throw new TypeError("Missing name");
      return lookup(data.doc, value);
    }
  }
  const proto = HTMLAllCollection.prototype;
  for (const name of ["length", "item", "namedItem"]) {
    Object.defineProperty(proto, name, {enumerable: true});
  }
  const ctor = Object.getOwnPropertyDescriptor(HTMLAllCollection.prototype, "constructor");
  delete HTMLAllCollection.prototype.constructor;
  Object.defineProperty(HTMLAllCollection.prototype, "constructor", ctor);
  Object.defineProperty(proto, Symbol.toStringTag, {value: "HTMLAllCollection", configurable: true});
  Object.defineProperty(proto, Symbol.iterator, {value: Array.prototype.values, configurable: true, writable: true});

  function make(doc, list) {
    const data = {doc, list};
    const caller = (value) => resolve(data, value);
    delete caller.name;
    delete caller.length;
    Object.setPrototypeOf(caller, proto);
    function find(target, key) {
      if (typeof key !== "string" || Reflect.has(target, key)) return undefined;
      const numeric = index(key);
      const value = resolve(data, key);
      if (value === null) return undefined;
      return {value, configurable: true, enumerable: numeric, writable: false};
    }
    const handler = {
      get(target, key, receiver) {
        const desc = find(target, key);
        return desc ? desc.value : Reflect.get(target, key, receiver);
      },
      has(target, key) { return Reflect.has(target, key) || !!find(target, key); },
      getOwnPropertyDescriptor(target, key) {
        return find(target, key) || Reflect.getOwnPropertyDescriptor(target, key);
      },
      defineProperty(target, key, desc) {
        if (typeof key === "string" && (index(key) || find(target, key))) return false;
        return Reflect.defineProperty(target, key, desc);
      },
      deleteProperty(target, key) {
        return !find(target, key) && Reflect.deleteProperty(target, key);
      },
      ownKeys(target) {
        const result = [];
        for (let i = 0; i < list.length; ++i) result.push(String(i));
        for (const key of lookup(doc)) {
          if (!index(key) && !Reflect.has(target, key)) result.push(key);
        }
        return result.concat(Reflect.ownKeys(target));
      },
      preventExtensions() { return false; }
    };
    return {caller, handler, register(value) {receivers.set(value, data);}};
  }
  return {HTMLAllCollection, make};
})
