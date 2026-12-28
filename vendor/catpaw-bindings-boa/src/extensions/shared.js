((connect) => {
  "use strict";
  const ports = new WeakMap(), errors = new WeakMap();
  class SharedWorker extends EventTarget {
    constructor(url, options = {}) {
      super();
      if (!arguments.length) throw new TypeError("A script URL is required");
      if (typeof options === "symbol") throw new TypeError("Invalid shared worker name");
      const [worker, port] = connect(String(url),
        options != null && Object(options) !== options ? {name: String(options)} : options);
      ports.set(this, port);
      worker.addEventListener("error", e => {
        const event = new ErrorEvent("error", {message:e.message, filename:e.filename, cancelable:true});
        if (!this.dispatchEvent(event)) e.preventDefault();
      });
    }
    get port() {
      if (!ports.has(this)) throw new TypeError("Illegal invocation");
      return ports.get(this);
    }
    get onerror() { return errors.get(this) ?? null; }
    set onerror(fn) {
      if (errors.has(this)) this.removeEventListener("error",errors.get(this));
      errors.delete(this);
      if(typeof fn === "function") {
        errors.set(this,fn);
        this.addEventListener("error",fn);
      }
    }
    get [Symbol.toStringTag]() { return "SharedWorker"; }
  }
  return SharedWorker;
})
