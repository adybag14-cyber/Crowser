// Session-local storage. Nothing grants persistent disk space in this profile.
((measure, windowRealm, access, automation) => {
  "use strict";
  const key = {};
  const illegal = () => { throw new TypeError("Illegal constructor"); };
  const check = value => {
    if (value !== storage) throw new TypeError("Illegal invocation");
    const bytes = measure();
    if (bytes === null) throw new TypeError("An opaque origin cannot access storage");
    return bytes;
  };
  class StorageManager {
    constructor(token) { if (token !== key) illegal(); }
    async persisted() { check(this); return false; }
    async estimate() {
      const [usage, quota] = check(this);
      return {usage, quota, usageDetails: {}};
    }
  }
  if (windowRealm) {
    Object.defineProperty(StorageManager.prototype, "persist", {
      value: async function persist() { check(this); return false; },
      enumerable: true, configurable: true, writable: true
    });
  }
  const names = new WeakMap();
  const permission = name => name === "persistent-storage" ? "denied" : access("state", name) ?? "denied";
  class PermissionStatus extends EventTarget {
    constructor(token, name) {
      super();
      if (token !== key) illegal();
      names.set(this, name);
    }
    get name() { if (!names.has(this)) illegal(); return names.get(this); }
    get state() { if (!names.has(this)) illegal(); return permission(names.get(this)); }
    get onchange() { return this._onchange ?? null; }
    set onchange(listener) {
      if (this._onchange) this.removeEventListener("change", this._onchange);
      this._onchange = typeof listener === "function" ? listener : null;
      if (this._onchange) this.addEventListener("change", this._onchange);
    }
  }
  class Permissions {
    constructor(token) { if (token !== key) illegal(); }
    async query(descriptor) {
      if (this !== permissions) throw new TypeError("Illegal invocation");
      const name = String(descriptor?.name);
      if (name !== "persistent-storage" && !(automation &&
          ["clipboard-read","clipboard-write","geolocation"].includes(name)))
        throw new TypeError("Unknown permission");
      return new PermissionStatus(key, name);
    }
  }
  const storage = new StorageManager(key);
  const permissions = new Permissions(key);
  for (const type of [StorageManager, Permissions, PermissionStatus]) {
    Object.defineProperty(type.prototype, Symbol.toStringTag, {value: type.name, configurable: true});
    for (const name of Object.getOwnPropertyNames(type.prototype)) {
      if (name !== "constructor") Object.defineProperty(type.prototype, name, {enumerable:true});
    }
  }
  const api = {storage, permissions, StorageManager, Permissions, PermissionStatus};
  if (!automation || !windowRealm) return api;

  class Clipboard extends EventTarget {
    constructor(token) { super(); if (token !== key) illegal(); }
    async readText() {
      if (this !== api.clipboard) throw new TypeError("Illegal invocation");
      const value = access("read");
      if (value === null) throw new DOMException("Clipboard read denied","NotAllowedError");
      return value;
    }
    async writeText(value) {
      if (this !== api.clipboard) throw new TypeError("Illegal invocation");
      if (!arguments.length) throw new TypeError("Text is required");
      if (!access("write", String(value))) throw new DOMException("Clipboard write denied","NotAllowedError");
    }
    get [Symbol.toStringTag]() { return "Clipboard"; }
  }
  function position(success, error) {
    if (permission("geolocation") !== "granted") {
      error?.({code:1,message:"Location permission denied",PERMISSION_DENIED:1,POSITION_UNAVAILABLE:2,TIMEOUT:3});
      return;
    }
    const point = access("position");
    if (!point) {
      error?.({code:2,message:"Position unavailable",PERMISSION_DENIED:1,POSITION_UNAVAILABLE:2,TIMEOUT:3});
      return;
    }
    const [latitude,longitude,accuracy] = point;
    const coords=Object.freeze({latitude,longitude,accuracy,altitude:null,altitudeAccuracy:null,heading:null,speed:null});
    success(Object.freeze({coords,timestamp:Date.now()}));
  }
  function checkCallbacks(success,error) {
    if (typeof success !== "function" || (error != null && typeof error !== "function"))
      throw new TypeError("Expected position callback");
  }
  const watches = new Map();
  let next = 1;
  class Geolocation {
    constructor(token) { if (token !== key) illegal(); }
    getCurrentPosition(success,error) {
      if (this !== api.geolocation) throw new TypeError("Illegal invocation");
      checkCallbacks(success,error);
      setTimeout(()=>position(success,error),0);
    }
    watchPosition(success,error) {
      if (this !== api.geolocation) throw new TypeError("Illegal invocation");
      checkCallbacks(success,error);
      const id=next++;
      const update=()=>{if(watches.has(id)) position(success,error);};
      watches.set(id,update);
      setTimeout(update,0);
      return id;
    }
    clearWatch(id) {
      if (this !== api.geolocation) throw new TypeError("Illegal invocation");
      watches.delete(Number(id)|0);
    }
    get [Symbol.toStringTag]() { return "Geolocation"; }
  }
  api.geolocation = new Geolocation(key);
  api.clipboard = new Clipboard(key);
  api.positionChanged = () => {for (const update of watches.values()) setTimeout(update,0);};
  return api;
})
