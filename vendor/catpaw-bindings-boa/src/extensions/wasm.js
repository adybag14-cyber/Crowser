((host, invoke) => {
  "use strict";
  const modules = new WeakMap(), instances = new WeakMap();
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
      return state.gc ? host("tableSize",state.instance,state.name) : address(state.slots.length,state.wide);
    }
    get(index) {
      const state = data(tables,this);
      const i = addressValue(index,state.wide);
      if (state.gc) return host("tableGet",state.instance,state.name,i);
      if (i >= state.slots.length) throw new RangeError("Table index out of bounds");
      return state.slots[i];
    }
    set(index,...args) {
      const state = data(tables,this);
      const i = addressValue(index,state.wide);
      if (state.gc) return host("tableSet",state.instance,state.name,i,args.length ? args[0] : null);
      if (i >= state.slots.length) throw new RangeError("Table index out of bounds");
      state.slots[i] = elementValue(state.element,args[0],!args.length);
    }
    grow(delta,...args) {
      const state = data(tables,this);
      const count = addressValue(delta,state.wide);
      if (state.gc) return host("tableGrow",state.instance,state.name,count,args.length ? args[0] : null);
      const init = elementValue(state.element,args[0],!args.length);
      const length = state.slots.length;
      if (length + count > 65536 || length + count > state.maximum) throw new RangeError("Table growth failed");
      state.slots.length = length + count;
      state.slots.fill(init,length);
      return address(length,state.wide);
    }
    type() {
      const state = data(tables,this);
      return describe(state,state.gc ? host("tableSize",state.instance,state.name) : state.slots.length);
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
      const value = state.gc ? v : globalValue(state.kind,v,false);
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

  function stringNamespace(options) {
    if (options != null) dictionary(options);
    const ns = options?.importedStringConstants;
    return ns == null ? null : `${ns}`.toWellFormed();
  }
  class Module {
    constructor(bytes,options = undefined) {
      const constants = stringNamespace(options);
      const proto = new.target.prototype;
      const value = host("compile", bytes, Object(proto) === proto ? proto : Module.prototype,constants);
      if (typeof value === "string") throw new CompileError(value);
      modules.set(value,constants);
      return value;
    }
    static imports(value) {
      return host("imports", moduleOf(value)).filter(row => row[3] !== modules.get(value)).map(([name,kind,_,module]) => ({module,name,kind}));
    }
    static exports(value) {
      return host("exports", moduleOf(value)).map(([name,kind]) => ({name,kind}));
    }
    static customSections(value, name) {
      if (arguments.length < 2) throw new TypeError("Missing section name");
      return host("sections", moduleOf(value), String(name));
    }
  }


  const tags = new WeakMap();
  class Tag {
    constructor(descriptor) {
      dictionary(descriptor);
      const parameters = descriptor.parameters;
      if (parameters == null || Object(parameters) !== parameters || typeof parameters[Symbol.iterator] !== "function") throw new TypeError("Expected tag parameters");
      const params = Array.from(parameters, v =>
        enumValue(v,["i32","i64","f32","f64","v128","externref","funcref","anyfunc"]));
      tags.set(this, params.map(t=>t==="anyfunc" ? "funcref" : t).join(","));
    }
    type() {
      if (!tags.has(this)) throw new TypeError("Incompatible tag receiver");
      const signature = tags.get(this);
      return {parameters:signature ? signature.split(",") : []};
    }
  }
  const exceptions = new WeakMap();
  const jsTag = new Tag({parameters:["externref"]});
  class Exception {
    constructor(tag,payload,options = undefined) {
      const signature = dataSignature(tag);
      if (payload == null || typeof payload !== "object" && typeof payload !== "function" ||
          typeof payload[Symbol.iterator] !== "function")
        throw new TypeError("Expected an iterable exception payload");
      const values = [...payload];
      if (options != null) dictionary(options);
      const trace = !!options?.traceStack;
      if (tag === jsTag || values.length !== signature.length)
        throw new TypeError("Invalid exception tag or payload");
      for (let i = 0; i < signature.length; ++i) {
        if (signature[i] === "v128") throw new TypeError("Cannot supply a vector payload");
        values[i] = globalValue(signature[i],values[i],false);
      }
      exceptions.set(this,{tag,values,stack:trace ? new Error().stack : undefined});
    }
    getArg(tag,index) {
      const state = data(exceptions,this);
      dataSignature(tag);
      const i = addressValue(index,false);
      if (tag !== state.tag) throw new TypeError("Exception tag mismatch");
      if (i >= state.values.length) throw new RangeError("Exception argument out of range");
      return state.values[i];
    }
    is(tag) {
      const state = data(exceptions,this);
      dataSignature(tag);
      return tag === state.tag;
    }
    get stack() { return data(exceptions,this).stack; }
  }
  function dataSignature(tag) {
    if (!tags.has(tag)) throw new TypeError("Expected a WebAssembly.Tag");
    const sig = tags.get(tag);
    return sig ? sig.split(",") : [];
  }

  class Instance {
    constructor(module, imports = undefined) {
      moduleOf(module);
      if (imports !== undefined && (imports === null ||
          (typeof imports !== "object" && typeof imports !== "function"))) {
        throw new TypeError("Expected an import object");
      }
      const required = host("imports", module);
      const constants = modules.get(module);
      if (imports === undefined && required.some(row => row[3] !== constants)) throw new TypeError("Missing import object");
      const bindings = [], states = [], exports = Object.create(null);
      const objects = {memory:[], global:[], function:[], table:[], tag:[]};
      for (const [name,kind,,source,type,mutable,min,max,wide,slot,bindingKind] of required) {
        // Wasmi uses a numeric export slot here. The reference interpreter
        // marks import-only store bindings explicitly with a boolean.
        const storeRef = bindingKind === true;
        const namespace = source === constants ? null : imports[source];
        if (source !== constants && Object(namespace) !== namespace) throw new TypeError("Missing WebAssembly import namespace");
        const value = source === constants ? name : namespace[name];
        if (kind === "tag") {
          if (tags.get(value) !== type) throw new LinkError("Incompatible tag import");
          objects.tag.push(value);
        } else if (kind === "function") {
          if (typeof value !== "function") throw new LinkError("Missing WebAssembly function import");
          const target = functions.get(value);
          bindings[slot] = target || value;
          objects.function.push(target ? value : undefined);
        } else if (kind === "memory") {
          const state = memories.get(value);
          if (!state || state.shared || state.wide !== wide || sizeOfMemory(state) < min ||
              (max !== undefined && (state.maximum === undefined || state.maximum > max))) {
            throw new LinkError("Incompatible memory import");
          }
          objects.memory.push(value);
          bindings[slot] = state;
        } else if (kind === "table") {
          const state=tables.get(value);
          const size = state?.gc ? host("tableSize",state.instance,state.name) : state?.slots.length;
          const element = state?.element==="anyfunc" ? "funcref" : state?.element;
          if (!state || state.wide!==wide || size<min ||
              (state.gc ? !storeRef : element!==type && !(element==="funcref" && type==="anyfunc")) ||
              (max!==undefined && (state.maximum===undefined || state.maximum>max))) throw new LinkError("Incompatible table import");
          objects.table.push(value);
          bindings[slot] = storeRef && !state.gc ? {__proto__:null} : state;
        } else if (kind === "global") {
          let global = value;
          if (!globals.has(global)) {
            const compatible = type === "externref" || (type === "funcref" ?
              value === null || functions.has(value) : typeof value === (type === "i64" ? "bigint" : "number"));
            if (mutable || !compatible) throw new LinkError("Global type mismatch");
            global = new Global({value:type},value);
          }
          const info = globals.get(global);
          const actual = info.kind === "anyfunc" ? "funcref" : info.kind;
          if (info.mutable !== mutable || (!(storeRef && info.gc) && actual !== type)) throw new LinkError("Global type mismatch");
          if (storeRef) {
            // Only the GC linker has access to the canonical type arena.
            // Never force a reference through the global's JS value getter.
            bindings[slot] = info.gc ? info : {__proto__:null};
            objects.global.push(global);
            continue;
          }
          objects.global.push(global);
          bindings[slot] = info.instance && type !== "v128" ? {__proto__:null, value:host("global",info.instance,info.name)} : info;
        } else throw new LinkError("Unsupported WebAssembly import");
      }
      const definitions = host("exports", module);
      // Bound the JS mirrors before allocating them. Wasmi also charges
      // unexported memories and every grow against this same limit.
      let available = host("memoryLimit") / pageSize;
      for (const memory of new Set(objects.memory)) available -= sizeOfMemory(memories.get(memory));
      const defined = new Set();
      for (const [,kind,,,,,minimum,,,index] of definitions) {
        if (kind === "memory" && index >= objects.memory.length && !defined.has(index)) {
          defined.add(index);
          available -= minimum;
        }
      }
      if (available < 0) throw new RangeError("WebAssembly instance exceeds the memory limit");
      let instance;
      for (let i = 0; i < definitions.length; ++i) {
        const [name,kind,length,,type,mutable,minimum,maximum,wide,index,slot,gc] = definitions[i];
        const group = objects[kind];
        let value = Object.hasOwn(group,index) ? group[index] : undefined;
        if (kind === "tag") {
          if (value === undefined) group[index] = value = new Tag({parameters:type ? type.split(",") : []});
          Object.defineProperty(exports,name,{value,enumerable:true});
          continue;
        }
        states[slot] = undefined;
        if (value === undefined) {
          if (kind === "memory") {
            value = new Memory({address:wide ? "i64" : "i32",initial:address(minimum,wide),
              maximum:maximum === undefined ? undefined : address(maximum,wide)});
            states[slot] = memories.get(value);
          } else if (kind === "table" && gc) {
            value = Object.create(Table.prototype);
            tables.set(value,{__proto__:null,gc,name,wide,element:type,maximum});
          } else if (kind === "table") {
            value = new Table({address:wide ? "i64" : "i32",element:type,initial:address(minimum,wide),
              maximum:maximum === undefined ? undefined : address(maximum,wide)},null);
            states[slot] = tables.get(value);
          } else if (kind === "global") {
            value = Object.create(Global.prototype);
            const state = {__proto__:null,kind:type,mutable,gc};
            globals.set(value,state);
            if (mutable || type === "v128") states[slot] = state;
            if (gc || !mutable || type === "v128") state.name = name;
          } else if (kind === "function") {
            value = (...args) => invoke.call(instance,name,RuntimeError,...args);
            Object.defineProperty(value,"length",{value:length,configurable:true});
            Object.defineProperty(value,"name",{value:String(index),configurable:true});
          } else throw new LinkError("Unsupported export type");
          group[index] = value;
        }
        Object.defineProperty(exports,name,{value,enumerable:true});
      }
      const wrapFunction = (target,length) => {
        const fn = (...args) => invoke.call(target,"",RuntimeError,...args);
        functions.set(fn,{__proto__:null,instance:target,name:""});
        Object.defineProperty(fn,"length",{value:length,configurable:true});
        return fn;
      };
      // Private tag identity belongs to the instance, including when the
      // same module is instantiated repeatedly.
      const exception = (index,parameters,payload) => {
        if (!Object.hasOwn(objects.tag,index)) objects.tag[index] = new Tag({parameters});
        return new Exception(objects.tag[index],payload);
      };
      try { instance = host("instantiate",module,bindings,states,wrapFunction,v=>functions.get(v),exception); }
      catch (e) {
        if (e instanceof TypeError) throw new LinkError(e.message);
        throw new RuntimeError(e.message);
      }
      for (const [name,kind] of definitions) {
        const value = exports[name];
        if (kind === "function" && !functions.has(value)) functions.set(value,{__proto__:null,instance,name});
        if (kind === "table" && tables.get(value).gc) tables.get(value).instance = instance;
        if (kind === "global") {
          const state = globals.get(value);
          if (state.name !== undefined && !state.instance) state.instance = instance;
        }
      }
      instances.set(this,Object.freeze(exports));

    }
    get exports() {
      if (!instances.has(this)) throw new TypeError("Expected a WebAssembly.Instance");
      return instances.get(this);
    }
  }

  function validate(bytes,options = undefined) { return host("validate",bytes,null,stringNamespace(options)); }
  async function compile(bytes,options = undefined) { return new Module(bytes,options); }
  async function instantiate(input, imports = undefined, options = undefined) {
    if (modules.has(input)) return new Instance(input,imports);
    const module = await compile(input,options);
    return {module, instance:new Instance(module,imports)};
  }
  async function compileStreaming(source,options = undefined) {
    const response=await source;
    if (!(response instanceof Response) || !response.ok ||
        (response.headers.get("Content-Type") ?? "").trim().toLowerCase() !== "application/wasm") {
      throw new TypeError("Expected an application/wasm response");
    }
    return compile(await response.arrayBuffer(),options);
  }
  async function instantiateStreaming(source, imports=undefined, options=undefined) {
    const module=await compileStreaming(source,options);
    return {module,instance:new Instance(module,imports)};
  }
  for (const ctor of [Module,Instance,Tag,Exception]) {
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{
      value:"WebAssembly."+ctor.name,configurable:true
    });
    for (const key of Object.getOwnPropertyNames(ctor.prototype)) {
      if (key !== "constructor") Object.defineProperty(ctor.prototype,key,{enumerable:true});
    }
  }
  for (const key of ["imports","exports","customSections"])
    Object.defineProperty(Module,key,{enumerable:true});
  const api = {};
  Object.defineProperty(api,"JSTag",{get(){return jsTag},enumerable:true,configurable:true});
  for (const [name,value] of Object.entries({
      Module, Instance, Tag, Exception, Memory, Table, Global, CompileError, LinkError, RuntimeError,
      compile, instantiate, validate, compileStreaming, instantiateStreaming
  })) Object.defineProperty(api,name,{value,writable:true,enumerable:![Module,Instance,Memory,Table,Global,Tag,Exception,CompileError,LinkError,RuntimeError].includes(value),configurable:true});
  Object.defineProperty(api,Symbol.toStringTag,{value:"WebAssembly",configurable:true});
  return api;
})
