// Session-local storage. Nothing grants persistent disk space in this profile.
((measure, windowRealm) => {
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
  class PermissionStatus extends EventTarget {
    constructor(token) {
      super();
      if (token !== key) illegal();
    }
    get name() { return "persistent-storage"; }
    get state() { return "denied"; }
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
      if (descriptor?.name !== "persistent-storage") throw new TypeError("Unknown permission");
      return new PermissionStatus(key);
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
  return {storage, permissions, StorageManager, Permissions, PermissionStatus};
})
