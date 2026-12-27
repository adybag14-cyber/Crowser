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

  const editingSet = WeakSet, intrinsicString = String;
  // Capture the evaluator and serializer once per realm. Page replacements
  // must remain visible to evaluated code without replacing the host bridge.
  const indirect = eval, encode = JSON.stringify, resolve = Promise.resolve.bind(Promise);
  const apply = Reflect.apply, then = Promise.prototype.then;
  const encodeResult = value => encode(value, (_,v) => typeof v === "bigint" ? intrinsicString(v) : v) ?? "null";
  const objectToString = Object.prototype.toString;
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
    makeEditor: factory => factory(editingSet, intrinsicString),
    evaluateJson: source => apply(then, resolve(indirect(source)), [encodeResult]),
    makeCloner: (factory, port, pipes, wasm) => factory(DOMException, objectToString, errorConstructors, port, pipes, wasm),
    jsonParse: JSON.parse,
    jsonStringify: JSON.stringify,
  };
})(globalThis);
