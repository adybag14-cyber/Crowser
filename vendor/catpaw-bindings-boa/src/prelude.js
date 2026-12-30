// Evaluated once per realm before any page script. Defines the pieces of the
// platform that are simplest to express in JavaScript and hands the host the
// functions it needs to keep (so that page scripts replacing globals such as
// JSON cannot interfere).
(function (global) {
  "use strict";

  const legacyCodes = {
    IndexSizeError: 1,
    HierarchyRequestError: 3,
    WrongDocumentError: 4,
    InvalidCharacterError: 5,
    NoModificationAllowedError: 7,
    NotFoundError: 8,
    NotSupportedError: 9,
    InUseAttributeError: 10,
    InvalidStateError: 11,
    SyntaxError: 12,
    InvalidModificationError: 13,
    NamespaceError: 14,
    InvalidAccessError: 15,
    TypeMismatchError: 17,
    SecurityError: 18,
    NetworkError: 19,
    AbortError: 20,
    URLMismatchError: 21,
    QuotaExceededError: 22,
    TimeoutError: 23,
    InvalidNodeTypeError: 24,
    DataCloneError: 25,
  };

  const exceptionState = new WeakMap();
  const stateOf = (object) => {
    const state = exceptionState.get(object);
    if (!state) throw new TypeError("Illegal invocation");
    return state;
  };

  class DOMException extends Error {
    constructor(message = "", name = "Error") {
      super();
      exceptionState.set(this, { message: String(message), name: String(name) });
    }
    get name() {
      return stateOf(this).name;
    }
    get message() {
      return stateOf(this).message;
    }
    get code() {
      return legacyCodes[stateOf(this).name] || 0;
    }
  }

  for (const key of ["name", "message", "code"]) {
    const descriptor = Object.getOwnPropertyDescriptor(DOMException.prototype, key);
    descriptor.enumerable = true;
    Object.defineProperty(DOMException.prototype, key, descriptor);
  }
  Object.defineProperty(DOMException.prototype, Symbol.toStringTag, {
    value: "DOMException",
    configurable: true,
  });
  Object.defineProperty(global, "DOMException", {
    value: DOMException,
    writable: true,
    configurable: true,
    enumerable: false,
  });

  const editingSet = WeakSet, editingMap = WeakMap, intrinsicString = String;
  // Capture the evaluator and serializer once per realm. Page replacements
  // must remain visible to evaluated code without replacing the host bridge.
  const indirect = eval, encode = JSON.stringify, resolve = Promise.resolve.bind(Promise);
  const apply = Reflect.apply, then = Promise.prototype.then;
  const promise=Promise, array=Array.isArray, create=Object.create, setProto=Object.setPrototypeOf;
  const proto=Object.prototype.isPrototypeOf, own=Object.hasOwn, keys=Object.keys;
  const set=Set, has=Set.prototype.has, add=Set.prototype.add, remove=Set.prototype.delete;
  let driver;
  const encodeResult = value => encode(value, (_,v) => typeof v === "bigint" ? intrinsicString(v) : v) ?? "null";
  const objectToString = Object.prototype.toString;
  const amounts = new WeakMap();
  class QuotaExceededError extends DOMException {
    constructor(message="", options={}) {
      super(message, "QuotaExceededError");
      const read = v => {
        if (v === undefined) return null;
        const n = +v;
        if (!Number.isFinite(n)) throw new TypeError("Expected finite amount");
        return n;
      };
      amounts.set(this, {quota: read(options?.quota), requested: read(options?.requested)});
    }
    get quota() { return amounts.get(this).quota; }
    get requested() { return amounts.get(this).requested; }
  }
  for (const name of ["quota", "requested"])
    Object.defineProperty(QuotaExceededError.prototype, name, {enumerable: true});
  Object.defineProperty(QuotaExceededError.prototype, Symbol.toStringTag, {
    value: "QuotaExceededError", configurable:true
  });
  Object.defineProperty(global, "QuotaExceededError", {
    value: QuotaExceededError, writable: true, configurable:true
  });

  const errorConstructors = {
    EvalError,
    RangeError,
    ReferenceError,
    SyntaxError,
    TypeError,
    URIError,
  };

  return {
    DOMException,
    isDOMException: exceptionState.has.bind(exceptionState),
    QuotaExceededError,
    makeEditor: factory => factory(editingSet, intrinsicString, editingMap),
    evaluateJson: (source,args,asynchronous,codec)=>{
      if(args===undefined)return apply(then,resolve(indirect(source)),[encodeResult]);
      // This codec lives in the host closure. It is never a property of Window.
      if(!driver)driver=indirect(codec)({global,indirect,resolve,apply,then,encode,promise,
        array,create,proto,setProto,own,keys,tag:objectToString,text:intrinsicString,
        set,has,add,remove});
      return driver(source,args,asynchronous);
    },
    makeCloner: (factory, port, pipes, wasm, canvas, files, geometry, transferable, media) => factory(DOMException, objectToString, errorConstructors, port, pipes, wasm, canvas, files, geometry, transferable, media),
    descriptors: {defineProperty: Object.defineProperty, getOwnPropertyDescriptor: Object.getOwnPropertyDescriptor},
    jsonParse: JSON.parse,
    jsonStringify: JSON.stringify,
  };
})(globalThis);
