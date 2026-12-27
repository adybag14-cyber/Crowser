(host) => {
  "use strict";
  // Keep WebIDL setlike/maplike operations independent of script changes to
  // Map.prototype or Set.prototype. Iterators follow live insertion order.
  const states = new WeakMap();
  const secret = Symbol();
  function valueOf(object) {
    const state = states.get(object);
    if (!state) throw new TypeError("Illegal invocation");
    return state;
  }
  function need(args, n) {
    if (args.length < n) throw new TypeError("Missing argument");
  }
  function keyOf(key) {
    if (typeof key === "symbol") throw new TypeError("Invalid highlight name");
    return String(key);
  }
  function range(value) {
    host("check", value);
    return value;
  }
  function add(s, key, value) {
    const entry = s.items.find(item => item.key === key);
    if (entry) entry.value = value;
    else s.items.push({key, value, serial: ++s.serial});
  }
  function remove(object, key) {
    const items = valueOf(object).items;
    const i = items.findIndex(row => row.key === key);
    if (i < 0) return false;
    items.splice(i, 1);
    publish(object);
    return true;
  }
  function* iterate(s, kind) {
    // Deletion can shift any earlier entries. Seek only when the saved
    // offset no longer follows the last returned serial.
    let serial = 0, index = 0;
    for (;;) {
      if (index && s.items[index - 1]?.serial !== serial) {
        index = 0;
        while (index < s.items.length && s.items[index].serial <= serial) index++;
      }
      if (index >= s.items.length) return;
      const item = s.items[index++];
      serial = item.serial;
      yield kind === 0 ? item.key : kind === 1 ? item.value : [item.key, item.value];
    }
  }
  function each(object, fn, receiver) {
    if (typeof fn !== "function") throw new TypeError("Expected callback");
    for (const [key, value] of iterate(valueOf(object), 2)) fn.call(receiver, value, key, object);
  }
  function publish(object) {
    const entries = valueOf(highlights).items;
    if (object !== highlights && !entries.some(item => item.value === object)) return;
    host("update", entries.map(({key,value}) => {
      const state = valueOf(value);
      return [key, state.priority, state.items.map(row => row.value)];
    }));
  }
  class Highlight {
    constructor(...ranges) {
      const s = {items:[], serial:0, priority:0, type:"highlight"};
      for (const r of ranges) add(s, range(r), r);
      states.set(this, s);
    }
    get [Symbol.toStringTag]() { return "Highlight"; }
    get priority() { return valueOf(this).priority; }
    set priority(v) { valueOf(this).priority = v >> 0; publish(this); }
    get type() { return valueOf(this).type; }
    set type(v) {
      v = keyOf(v);
      if (["highlight", "spelling-error", "grammar-error"].includes(v)) valueOf(this).type = v;
    }
    get size() { return valueOf(this).items.length; }
    add(r) { need(arguments, 1); add(valueOf(this), range(r), r); publish(this); return this; }
    delete(r) { need(arguments, 1); return remove(this, range(r)); }
    has(r) { need(arguments, 1); range(r); return valueOf(this).items.some(row => row.key === r); }
    clear() { valueOf(this).items.length = 0; publish(this); }
    keys() { return iterate(valueOf(this), 0); }
    values() { return iterate(valueOf(this), 1); }
    entries() { return iterate(valueOf(this), 2); }
    forEach(fn, receiver = undefined) { each(this, fn, receiver); }
  }
  class HighlightRegistry {
    constructor(key) {
      if (key !== secret) throw new TypeError("Illegal constructor");
      states.set(this, {items:[], serial:0});
    }
    get [Symbol.toStringTag]() { return "HighlightRegistry"; }
    get size() { return valueOf(this).items.length; }
    get(name) {
      need(arguments, 1);
      const key = keyOf(name);
      return valueOf(this).items.find(row => row.key === key)?.value;
    }
    set(name, value) {
      need(arguments, 2);
      if (!states.has(value) || value === highlights) throw new TypeError("Expected Highlight");
      add(valueOf(this), keyOf(name), value);
      publish(this);
      return this;
    }
    has(name) { need(arguments, 1); const key = keyOf(name); return valueOf(this).items.some(row => row.key === key); }
    delete(name) { need(arguments, 1); return remove(this, keyOf(name)); }
    clear() { valueOf(this).items.length = 0; publish(this); }
    keys() { return iterate(valueOf(this), 0); }
    values() { return iterate(valueOf(this), 1); }
    entries() { return iterate(valueOf(this), 2); }
    forEach(fn, receiver = undefined) { each(this, fn, receiver); }
    highlightsFromPoint(x, y, options = {}) {
      need(arguments, 2);
      x = +x;
      y = +y;
      if (!Number.isFinite(x) || !Number.isFinite(y) || (options != null && !["object","function"].includes(typeof options)))
        throw new TypeError("Invalid point or options");
      const roots = Array.from(options?.shadowRoots ?? []);
      if (roots.some(root => !(root instanceof ShadowRoot))) throw new TypeError("Expected ShadowRoot");
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return [];
      const hits = [];
      const ordered = valueOf(this).items.slice().sort((a,b) =>
        valueOf(b.value).priority - valueOf(a.value).priority || b.serial - a.serial);
      for (const {value:highlight} of ordered) {
        if (hits.some(hit => hit.highlight === highlight)) continue;
        const ranges = [];
        for (const {value:r} of valueOf(highlight).items) {
          const root = r.startContainer.getRootNode();
          if ((root === document || roots.includes(root)) && host("hit", r, x, y)) ranges.push(r);
        }
        if (ranges.length) hits.push({highlight, ranges});
      }
      return hits;
    }
  }
  const highlights = new HighlightRegistry(secret);
  Object.defineProperty(Highlight.prototype, Symbol.iterator, {value:Highlight.prototype.values, writable:true, configurable:true});
  Object.defineProperty(HighlightRegistry.prototype, Symbol.iterator, {value:HighlightRegistry.prototype.entries, writable:true, configurable:true});
  return {Highlight, HighlightRegistry, highlights};
}
