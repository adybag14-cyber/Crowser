// Factory invoked on first use. Its only inputs are private references
// captured before page scripts can replace globals or prototype methods.
(function (global, Error, TypeError, WeakMap, editingSet, intrinsicString,
           EvalError, RangeError, ReferenceError, SyntaxError, URIError,
           encode, parse, apply, own,
           objectToString, defineProperty, getOwnPropertyDescriptor, finite,
           weakGet, weakSet, weakHas) {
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
    const state = apply(weakGet, exceptionState, [object]);
    if (!state) throw new TypeError("Illegal invocation");
    return state;
  };

  class DOMException extends Error {
    constructor(message = "", name = "Error") {
      super();
      apply(weakSet, exceptionState, [this, { message: intrinsicString(message), name: intrinsicString(name) }]);
    }
    get name() {
      return stateOf(this).name;
    }
    get message() {
      return stateOf(this).message;
    }
    get code() {
      const name = stateOf(this).name;
      return own(legacyCodes, name) ? legacyCodes[name] : 0;
    }
  }

  const amounts = new WeakMap();
  class QuotaExceededError extends DOMException {
    constructor(message="", options={}) {
      super(message, "QuotaExceededError");
      const read = v => {
        if (v === undefined) return null;
        const n = +v;
        if (!finite(n)) throw new TypeError("Expected finite amount");
        return n;
      };
      apply(weakSet, amounts, [this, {quota: read(options?.quota), requested: read(options?.requested)}]);
    }
    get quota() { return apply(weakGet, amounts, [this]).quota; }
    get requested() { return apply(weakGet, amounts, [this]).requested; }
  }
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
    isDOMException: object => apply(weakHas, exceptionState, [object]),
    QuotaExceededError,
    makeEditor: factory => factory(editingSet, intrinsicString, WeakMap),
    makeCloner: (factory, port, pipes, wasm, canvas, files, geometry, transferable, media) => factory(DOMException, objectToString, errorConstructors, port, pipes, wasm, canvas, files, geometry, transferable, media),
    descriptors: {defineProperty, getOwnPropertyDescriptor},
    jsonParse: parse,
    jsonStringify: encode,
  };
})
