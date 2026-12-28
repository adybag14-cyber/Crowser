(visible => {
  "use strict";
  const token = {};
  const instances = new WeakSet();
  class BarProp {
    constructor(key) {
      if (key !== token) throw new TypeError("Illegal constructor");
      instances.add(this);
    }
    get visible() {
      if (!instances.has(this)) throw new TypeError("Illegal invocation");
      return visible();
    }
    get [Symbol.toStringTag]() { return "BarProp"; }
  }
  Object.defineProperty(BarProp.prototype, "visible", {enumerable:true});
  const props = {BarProp};
  for (const name of ["locationbar","menubar","personalbar","scrollbars","statusbar","toolbar"]) {
    props[name] = new BarProp(token);
  }
  return props;
})
