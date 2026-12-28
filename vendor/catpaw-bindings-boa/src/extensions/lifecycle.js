((access) => {
  "use strict";
  const stored = new WeakMap();
  class PageTransitionEvent extends Event {
    constructor(type, init = {}) {
      if (arguments.length === 0) throw new TypeError("Event type required");
      super(type, init);
      stored.set(this, Boolean(init?.persisted));
    }
    get persisted() {
      if (stored.has(this)) return stored.get(this);
      return access(this, "persisted");
    }
    get [Symbol.toStringTag]() { return "PageTransitionEvent"; }
  }
  class BeforeUnloadEvent extends Event {
    constructor() { throw new TypeError("Illegal constructor"); }
    get returnValue() { return access(this, "get"); }
    set returnValue(value) { access(this, "set", `${value}`); }
    get [Symbol.toStringTag]() { return "BeforeUnloadEvent"; }
  }
  Object.defineProperty(PageTransitionEvent.prototype,"persisted",{enumerable:true});
  Object.defineProperty(BeforeUnloadEvent.prototype,"returnValue",{enumerable:true});
  return { BeforeUnloadEvent, PageTransitionEvent };
})
