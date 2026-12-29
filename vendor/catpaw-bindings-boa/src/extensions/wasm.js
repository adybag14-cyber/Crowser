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

  const memories = new WeakMap(), tables = new WeakMap(), globals = new WeakMap();
  const functions = new WeakMap();
  const pageSize = 65536;
  function data(map, object) {
    const result = map.get(object);
    if (!result) throw new TypeError("Incompatible WebAssembly receiver");
    return result;
  }
  function dictionary(desc) {
    if (Object(desc) !== desc) throw new TypeError("Expected a WebAssembly descriptor");
  }
  function enumValue(input, names) {
    const value = String(input);
    if (!names.includes(value)) throw new TypeError("Invalid WebAssembly descriptor value");
    return value;
  }
  function addressValue(input, wide) {
    if (wide) {
      // ToBigInt rejects numbers. Preserve the numeric value until range
      // validation, including for objects with observable conversion hooks.
      const value = BigInt.asIntN(128,input);
      if (value < 0n || value > 18446744073709551615n) throw new TypeError("Invalid 64-bit index");
      return Number(value);
    }
    const v = Math.trunc(+input);
    if (!Number.isFinite(v) || v < 0 || v >= 4294967296) throw new TypeError("Invalid 32-bit index");
    return v === 0 ? 0 : v;
  }
  function address(n, wide) { return wide ? BigInt(n) : n; }
  function limits(desc,table) {
    dictionary(desc);
    const addr = desc.address;
    const wide = addr !== undefined && enumValue(addr,["i32","i64"]) === "i64";
    const element = table ? enumValue(desc.element,["anyfunc","funcref","externref"]) : undefined;
    const initial = desc.initial;
    let size = initial === undefined ? undefined : addressValue(initial,wide);
    const max = desc.maximum;
    const maximum = max === undefined ? undefined : addressValue(max,wide);
    const minimum = desc.minimum;
    if (minimum !== undefined) {
      if (initial !== undefined) throw new TypeError("Provide only one initial size");
      size = addressValue(minimum,wide);
    }
    const shared = !table && Boolean(desc.shared);
    if (size === undefined) throw new TypeError("Missing initial size");
    if (shared && maximum === undefined) throw new TypeError("Shared memory needs a maximum");
    if (maximum !== undefined && size > maximum) throw new RangeError("Initial size exceeds maximum");
    return {__proto__:null,element,wide,size,maximum,shared};
  }
  function describe(state,length) {
    const result = {};
    if (state.element) result.element = state.element;
    if (state.maximum !== undefined) result.maximum = address(state.maximum,state.wide);
    result.minimum = address(length,state.wide);
    if (!state.element) result.shared = state.shared;
    if (state.wide) result.address = "i64";
    return result;
  }
  function sizeOfMemory(state) {
    return state.length.call(state.growable || state.buffer) / pageSize;
  }
  function exposeMemory(state, pages, resizable) {
    const max = state.maximum === undefined ? undefined : state.maximum * pageSize;
    const buffer = host("memory",state.buffer,pages * pageSize,max,state.shared,resizable);
    if (state.shared) Object.freeze(buffer);
    state.resizable = resizable;
    state.buffer = buffer;
    // A previously returned growable SAB can be grown independently.
    if (state.shared && resizable) state.growable = buffer;
    return buffer;
  }
  function refreshMemory(state) {
    if (state.shared && !state.resizable && state.growable &&
        state.length.call(state.growable) !== state.length.call(state.buffer)) {
      exposeMemory(state, sizeOfMemory(state), false);
    }
    return state.buffer;
  }
  class Memory {
    constructor(descriptor) {
      const state = limits(descriptor,false);
      const bound = state.wide ? 281474976710656 : 65536;
      if (state.size > bound || state.maximum > bound) throw new RangeError("Invalid memory page count");
      const buffer = exposeMemory(state,state.size,false);
      state.length = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(buffer),"byteLength").get;
      memories.set(this,state);
    }
    get buffer() { return refreshMemory(data(memories,this)); }
    grow(delta) {
      const state = data(memories,this);
      const count = addressValue(delta,state.wide);
      const old = sizeOfMemory(state);
      if (count + old > state.maximum) throw new RangeError("Memory growth failed");
      exposeMemory(state, old + count, state.resizable);
      return address(old,state.wide);
    }
    toFixedLengthBuffer() {
      const state = data(memories,this);
      if (!state.resizable) return refreshMemory(state);
      return exposeMemory(state,sizeOfMemory(state),false);
    }
    toResizableBuffer() {
      const state = data(memories,this);
      if (state.maximum === undefined) throw new TypeError("Memory has no maximum");
      if (state.resizable) return state.buffer;
      return exposeMemory(state,sizeOfMemory(state),true);
    }
    type() {
      const state = data(memories,this);
      return describe(state,sizeOfMemory(state));
    }
  }

  function elementValue(kind, value, absent) {
    if (kind === "externref") return value;
    if (absent || value === null) return null;
    if (!functions.has(value)) throw new TypeError("Expected a WebAssembly function");
    return value;
  }
  class Table {
    constructor(descriptor, ...args) {
      const state = limits(descriptor,true);
      const init = elementValue(state.element,args[0],!args.length);
      if (state.size > 65536) throw new RangeError("Table exceeds the browser element limit");
      state.slots = new Array(state.size).fill(init);
      tables.set(this,state);
    }
    get length() {
      const state = data(tables,this);
      return address(state.slots.length,state.wide);
    }
    get(index) {
      const state = data(tables,this);
      const i = addressValue(index,state.wide);
      if (i >= state.slots.length) throw new RangeError("Table index out of bounds");
      return state.slots[i];
    }
    set(index,...args) {
      const state = data(tables,this);
      const i = addressValue(index,state.wide);
      if (i >= state.slots.length) throw new RangeError("Table index out of bounds");
      state.slots[i] = elementValue(state.element,args[0],!args.length);
    }
    grow(delta,...args) {
      const state = data(tables,this);
      const count = addressValue(delta,state.wide);
      const init = elementValue(state.element,args[0],!args.length);
      const length = state.slots.length;
      if (length + count > 65536 || length + count > state.maximum) throw new RangeError("Table growth failed");
      state.slots.length = length + count;
      state.slots.fill(init,length);
      return address(length,state.wide);
    }
    type() {
      const state = data(tables,this);
      return describe(state,state.slots.length);
    }
  }

  function globalValue(kind, value, initial) {
    switch(kind) {
      case "i32": return value | 0;
      case "i64": return initial && value === undefined ? 0n : BigInt.asIntN(64,value);
      case "f32": return initial && value === undefined ? 0 : Math.fround(+value);
      case "f64": return initial && value === undefined ? 0 : +value;
      default: return elementValue(kind,value,initial && value === undefined);
    }
  }
  class Global {
    constructor(descriptor,...args) {
      dictionary(descriptor);
      const mutable = Boolean(descriptor.mutable);
      const kind = enumValue(descriptor.value,["i32","i64","f32","f64","externref","anyfunc","funcref"]);
      globals.set(this,{kind,mutable,value:globalValue(kind,args[0],true)});
    }
    get value() {
      const state=data(globals,this);
      return state.instance ? host("global",state.instance,state.name) : state.value;
    }
    set value(v) {
      const state = data(globals,this);
      if (!state.mutable) throw new TypeError("Immutable WebAssembly.Global");
      const value = globalValue(state.kind,v,false);
      if (state.instance) host("global",state.instance,state.name,value);
      else state.value = value;
    }
    valueOf() {
      const state=data(globals,this);
      return state.instance ? host("global",state.instance,state.name) : state.value;
    }
    type() {
      const {mutable,kind} = data(globals,this);
      return {mutable,value:kind};
    }
  }
  for (const Ctor of [Memory, Table, Global]) {
    for (const key of Object.getOwnPropertyNames(Ctor.prototype)) {
      if (key !== "constructor") Object.defineProperty(Ctor.prototype,key,{enumerable:true});
    }
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:"WebAssembly."+Ctor.name,configurable:true});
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
      if (required.length && imports === undefined) throw new TypeError("Missing import object");
      const bindings = [];
      let memory;
      for (const [name,kind,,source,type,mutable,min,max,wide] of required) {
        const namespace = imports[source];
        if (Object(namespace) !== namespace) throw new TypeError("Missing WebAssembly import namespace");
        const value = namespace[name];
        if (kind === "function") {
          if (typeof value !== "function") throw new LinkError("Missing WebAssembly function import");
          bindings.push(functions.get(value) || value);
        } else if (kind === "memory") {
          const state = memories.get(value);
          if (!state || state.shared || state.wide !== wide || sizeOfMemory(state) < min ||
              (max !== undefined && (state.maximum === undefined || state.maximum > max))) {
            throw new LinkError("Incompatible memory import");
          }
          if (memory) throw new LinkError("This interpreter store allows one memory");
          memory = value;
          bindings.push(state);
        } else if (kind === "global" && !mutable) {
          if (globals.has(value)) {
            const info=globals.get(value);
            if (info.kind !== type || info.mutable) throw new LinkError("WebAssembly global type mismatch");
            bindings.push(info.instance ? host("global",info.instance,info.name) : info.value);
          } else {
            if (typeof value !== (type === "i64" ? "bigint" : "number")) throw new LinkError("Global type mismatch");
            bindings.push(value);
          }
        } else throw new LinkError("Unsupported WebAssembly import");
      }
      const definitions = host("exports", module);
      for (const [name,kind,,,,,minimum,maximum,wide] of definitions) {
        if (kind === "memory" && !memory) {
          memory = new Memory({
            address:wide ? "i64" : "i32",
            initial:address(minimum,wide),
            maximum:maximum === undefined ? undefined : address(maximum,wide)
          });
        }
      }
      if (definitions.some(([,kind]) => kind !== "function" && kind !== "global" && kind !== "memory")) {
        throw new LinkError("Unsupported export type");
      }
      let instance;
      try { instance = host("instantiate",module,bindings,memory && memories.get(memory)); }
      catch (e) {
        if (e instanceof TypeError) throw new LinkError(e.message);
        throw new RuntimeError(e.message);
      }
      const exports = Object.create(null);
      for (const [name,kind,length,,type,mutable] of definitions) {
        if (kind === "memory") {
          Object.defineProperty(exports,name,{value:memory,enumerable:true});
          continue;
        }
        if (kind === "global") {
          const global = Object.create(Global.prototype);
          globals.set(global,{kind:type,mutable,instance,name});
          Object.defineProperty(exports,name,{value:global,enumerable:true});
          continue;
        }
        const fn = (...args) => invoke.call(instance,name,RuntimeError,...args);
        functions.set(fn,{__proto__:null,instance,name});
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
      Module, Instance, Memory, Table, Global, CompileError, LinkError, RuntimeError,
      compile, instantiate, validate, compileStreaming, instantiateStreaming
  })) Object.defineProperty(api,name,{value,writable:true,configurable:true});
  Object.defineProperty(api,Symbol.toStringTag,{value:"WebAssembly",configurable:true});
  return api;
})
