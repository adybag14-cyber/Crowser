// HTML's obsolete External interface retains two receiver-checked
// methods. They have no effect on the device or its search providers.
(() => {
  "use strict";
  class External {
    constructor() { throw new TypeError("Illegal constructor"); }
    AddSearchProvider() {
      if (this !== external) throw new TypeError("Illegal invocation");
    }
    IsSearchProviderInstalled() {
      if (this !== external) throw new TypeError("Illegal invocation");
    }
  }
  const external = Object.create(External.prototype);
  for (const name of ["AddSearchProvider","IsSearchProviderInstalled"])
    Object.defineProperty(External.prototype, name, {enumerable:true});
  const ctor = Object.getOwnPropertyDescriptor(External.prototype, "constructor");
  delete External.prototype.constructor;
  Object.defineProperty(External.prototype, "constructor", ctor);
  Object.defineProperty(External.prototype, Symbol.toStringTag, {
    configurable:true, value:"External"
  });
  return {External, external};
})
