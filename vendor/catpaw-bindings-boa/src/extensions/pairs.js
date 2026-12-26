(prototype, name, pairs) => {
  "use strict";
  const state = new WeakMap();
  const base = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));
  const iterator = Object.create(base);
  Object.defineProperty(iterator, Symbol.toStringTag, {value: name + " Iterator", configurable: true});
  Object.defineProperty(iterator, "next", {
    writable: true, configurable: true, enumerable: true,
    value: function next() {
      const s = state.get(this);
      if (!s) throw new TypeError("Invalid iterator");
      if (s.target) {
        const entries = pairs.call(s.target);
        if (s.index < entries.length) {
          const pair = entries[s.index++];
          return {value: s.kind === 2 ? pair : pair[s.kind], done: false};
        }
        s.target = null;
      }
      return {value: undefined, done: true};
    }
  });
  function make(target, kind) {
    pairs.call(target); // Perform the brand check before returning an iterator.
    const result = Object.create(iterator);
    state.set(result, {target, kind, index: 0});
    return result;
  }
  const methods = {
    entries() { return make(this, 2); },
    keys() { return make(this, 0); },
    values() { return make(this, 1); },
    forEach(callback) {
      if (typeof callback !== "function") throw new TypeError("Callback required");
      const it = make(this, 2);
      for (const [key, value] of it) callback.call(arguments[1], value, key, this);
    }
  };
  Object.defineProperties(prototype, Object.getOwnPropertyDescriptors(methods));
  Object.defineProperty(prototype, Symbol.iterator, {
    value: methods.entries, writable: true, configurable: true
  });
}
