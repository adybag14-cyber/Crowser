((host, invoke) => {
  "use strict";
  const modules = new WeakSet(), instances = new WeakMap();
  class CompileError extends Error {}
  class LinkError extends Error {}
  class RuntimeError extends Error {}
  for (const cls of [CompileError, LinkError, RuntimeError]) {
    Object.defineProperty(cls.prototype, "name", {value:cls.name,writable:true,configurable:true});
  }
  function moduleOf(value) {
    if (!modules.has(value)) throw new TypeError("Expected a WebAssembly.Module");
    return value;
  }

  class Module {
    constructor(bytes) {
      const value = host("compile", bytes, new.target.prototype);
      if (typeof value === "string") throw new CompileError(value);
      modules.add(value);
      return value;
    }
    static imports(value) {
      return host("imports", moduleOf(value)).map(([name,kind,_,module]) => ({module,name,kind}));
    }
    static exports(value) {
      return host("exports", moduleOf(value)).map(([name,kind]) => ({name,kind}));
    }
    static customSections(value, name) {
      if (arguments.length < 2) throw new TypeError("Missing section name");
      return host("sections", moduleOf(value), String(name));
    }
    get [Symbol.toStringTag]() { return "WebAssembly.Module"; }
  }

  class Instance {
    constructor(module, imports = undefined) {
      moduleOf(module);
      if (imports !== undefined && (imports === null ||
          (typeof imports !== "object" && typeof imports !== "function"))) {
        throw new TypeError("Expected an import object");
      }
      const required = host("imports", module);
      if (required.length > 0) {
        if (imports === undefined) throw new TypeError("Missing import object");
        throw new LinkError("Host imports are not supported");
      }
      const definitions = host("exports", module);
      if (definitions.some(([,kind]) => kind !== "function")) {
        throw new LinkError("Only function exports are supported");
      }
      let instance;
      try { instance = host("instantiate",module); }
      catch (e) { throw new RuntimeError(e.message); }
      const exports = Object.create(null);
      for (const [name,kind,length] of definitions) {
        const fn = (...args) => {
          try { return invoke.call(instance,name,...args); }
          catch (e) {
            if (e instanceof RangeError) throw new RuntimeError(e.message);
            throw e;
          }
        };
        Object.defineProperty(fn,"length",{value:length,configurable:true});
        Object.defineProperty(fn,"name",{value:name,configurable:true});
        Object.defineProperty(exports,name,{value:fn,enumerable:true});
      }
      instances.set(this,Object.freeze(exports));
    }
    get exports() {
      if (!instances.has(this)) throw new TypeError("Expected a WebAssembly.Instance");
      return instances.get(this);
    }
    get [Symbol.toStringTag]() { return "WebAssembly.Instance"; }
  }

  function validate(bytes) { return host("validate",bytes); }
  async function compile(bytes) { return new Module(bytes); }
  async function instantiate(input, imports = undefined) {
    if (modules.has(input)) return new Instance(input,imports);
    const module = new Module(input);
    return {module, instance:new Instance(module,imports)};
  }
  async function compileStreaming(source) {
    const response=await source;
    if (!(response instanceof Response) || !response.ok ||
        (response.headers.get("Content-Type") ?? "").trim().toLowerCase() !== "application/wasm") {
      throw new TypeError("Expected an application/wasm response");
    }
    return compile(await response.arrayBuffer());
  }
  async function instantiateStreaming(source, imports=undefined) {
    const module=await compileStreaming(source);
    return {module,instance:new Instance(module,imports)};
  }
  const api = {};
  for (const [name,value] of Object.entries({
      Module, Instance, CompileError, LinkError, RuntimeError,
      compile, instantiate, validate, compileStreaming, instantiateStreaming
  })) Object.defineProperty(api,name,{value,writable:true,configurable:true});
  Object.defineProperty(api,Symbol.toStringTag,{value:"WebAssembly",configurable:true});
  return api;
})
