(activation => {
  "use strict";
  function illegal() { throw new TypeError("Illegal invocation"); }
  function expose(C) {
    Object.defineProperty(globalThis,C.name,{value:C,writable:true,configurable:true});
    Object.defineProperty(C.prototype,Symbol.toStringTag,{value:C.name,configurable:true});
    for (const k of Object.getOwnPropertyNames(C.prototype)) {
      if (k !== "constructor") Object.defineProperty(C.prototype,k,{enumerable:true});
    }
  }
  class UserActivation {
    constructor() { illegal(); }
    get hasBeenActive() { if (this !== active) illegal(); return activation(true); }
    get isActive() { if (this !== active) illegal(); return activation(false); }
  }
  const active = Object.create(UserActivation.prototype);
  expose(UserActivation);
  Object.defineProperties(Navigator.prototype,Object.getOwnPropertyDescriptors({
    get userActivation() { if (!(this instanceof Navigator)) illegal(); return active; }
  }));

  const live = new Set(), watchers = new WeakMap();
  function state(watcher) { return watchers.get(watcher) || illegal(); }
  function destroy(watcher) {
    const d = state(watcher);
    if (!live.delete(watcher)) return;
    if (d.signal) d.signal.removeEventListener("abort",d.abort);
  }
  function close(watcher) {
    state(watcher);
    if (live.has(watcher)) {
      destroy(watcher);
      watcher.dispatchEvent(new Event("close"));
    }
  }
  function request(watcher,cancelable) {
    const d = state(watcher);
    if (d.canceling || !live.has(watcher)) return;
    d.canceling = true;
    let proceed;
    try { proceed = watcher.dispatchEvent(new Event("cancel",{cancelable})); }
    finally { d.canceling = false; }
    if (proceed) close(watcher);
  }
  class CloseWatcher extends EventTarget {
    constructor(options = {}) {
      super();
      if (options != null && Object(options) !== options) illegal();
      const signal = options?.signal;
      if (signal !== undefined && !(signal instanceof AbortSignal)) illegal();
      const d = {signal,abort:()=>destroy(this)};
      watchers.set(this,d);
      if (signal?.aborted) return;
      live.add(this);
      if (signal) signal.addEventListener("abort",d.abort,{once:true});
    }
    requestClose() { request(this,true); }
    close() { close(this); }
    destroy() { destroy(this); }
  }
  for (const event of ["cancel","close"]) {
    const key = "on"+event;
    Object.defineProperties(CloseWatcher.prototype,Object.getOwnPropertyDescriptors({
      get [key]() { return state(this)[key] ?? null; },
      set [key](v) {
        const d = state(this);
        if (d[key]) this.removeEventListener(event,d[key]);
        d[key] = typeof v === "function" ? v : null;
        if (d[key]) this.addEventListener(event,v);
      }
    }));
  }
  expose(CloseWatcher);
  addEventListener("keydown",event => {
    if (event.isTrusted && !event.defaultPrevented && event.key === "Escape" && live.size)
      request(Array.from(live).pop(),activation(false));
  });
  class VisibilityStateEntry extends PerformanceEntry {
    constructor() { illegal(); }
    get name() { return super.name; }
    get entryType() { return super.entryType; }
    get startTime() { return super.startTime; }
    get duration() { return super.duration; }
  }
  expose(VisibilityStateEntry);

  // JS-backed IDL members need the same descriptors as generated ones.
  // Private construction tokens are not public constructor arguments.
  for (const C of [TextTrackCue,TextTrackCueList,TextTrack,ValidityState]) {
    if (C === TextTrackCue || C === TextTrackCueList)
      Object.defineProperty(C,"length",{value:0,configurable:true});
    for (const key of Object.getOwnPropertyNames(C.prototype)) {
      if (key === "constructor") continue;
      const desc = Object.getOwnPropertyDescriptor(C.prototype,key);
      if (!desc.configurable) continue;
      if (C === TextTrackCue && (key === "onenter" || key === "onexit")) {
        const get = desc.get, set = desc.set;
        const brand = Object.getOwnPropertyDescriptor(C.prototype,"track").get;
        desc.get = function() { brand.call(this); return get.call(this); };
        desc.set = function(v) { brand.call(this); set.call(this,v); };
      }
      for (const kind of ["get","set"]) {
        const fn = desc[kind], name = kind+" "+key;
        if (fn && fn.name !== name) Object.defineProperty(fn,"name",{value:name,configurable:true});
      }
      desc.enumerable = true;
      Object.defineProperty(C.prototype,key,desc);
    }
  }
})
