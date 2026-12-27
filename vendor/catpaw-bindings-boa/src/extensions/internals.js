((native, validity) => {
  "use strict";
  const hosts = new WeakMap(), contents = new WeakMap(), metadata = new WeakMap();
  const flags = ["valueMissing", "typeMismatch", "patternMismatch", "tooLong",
      "tooShort", "rangeUnderflow", "rangeOverflow", "stepMismatch", "badInput", "customError"];
  function host(obj) {
    if (!hosts.has(obj)) throw new TypeError("Illegal invocation");
    return hosts.get(obj);
  }
  function requireControl(obj) {
    const element = host(obj);
    if (!metadata.get(obj).form) {
      throw new DOMException("Element is not form-associated", "NotSupportedError");
    }
    return element;
  }
  function state(obj) {
    if (!contents.has(obj)) throw new TypeError("Illegal invocation");
    return contents.get(obj);
  }
  function change(obj) {
    native(host(obj), "states", Array.from(state(obj)));
  }
  function token(args) {
    if (!args.length || typeof args[0] === "symbol") throw new TypeError("Expected a string");
    return String(args[0]);
  }

  class CustomStateSet {
    constructor() { throw new TypeError("Illegal constructor"); }
    get size() { return state(this).size; }
    has(value) { return state(this).has(token(arguments)); }
    add(value) {
      const items = state(this), name = token(arguments);
      if (!items.has(name)) { items.add(name); change(this); }
      return this;
    }
    clear() {
      const items = state(this);
      if (items.size) { items.clear(); change(this); }
    }
    delete(value) {
      const changed = state(this).delete(token(arguments));
      if (changed) change(this);
      return changed;
    }
    keys() { return state(this).keys(); }
    values() { return state(this).values(); }
    entries() { return state(this).entries(); }
    forEach(callback, receiver = undefined) {
      if (typeof callback !== "function") throw new TypeError("Expected callback");
      state(this).forEach(key => callback.call(receiver, key, key, this));
    }
    get [Symbol.toStringTag]() { return "CustomStateSet"; }
  }
  Object.defineProperty(CustomStateSet.prototype, Symbol.iterator, {
    value: CustomStateSet.prototype.values, writable: true, configurable: true
  });

  class ElementInternals {
    constructor() { throw new TypeError("Illegal constructor"); }
    get [Symbol.toStringTag]() { return "ElementInternals"; }
    get shadowRoot() { return native(host(this), "shadow"); }
    get states() { host(this); return metadata.get(this).states; }
    get form() { return native(requireControl(this), "form"); }
    get labels() {
      const control = requireControl(this);
      const data = metadata.get(this);
      return data.labels ?? (data.labels = native(control, "labels"));
    }
    get willValidate() { return native(requireControl(this), "candidate"); }
    get validationMessage() { return native(requireControl(this), "message"); }
    get validity() { return validity(requireControl(this)); }
    setFormValue(value, state = value) {
      if (!arguments.length) throw new TypeError("Form value required");
      const element = requireControl(this);
      native(element, "value", value);
      metadata.get(this).state = state;
    }
    setValidity(options = {}, message = "", anchor = undefined) {
      const element = requireControl(this);
      let mask = 0;
      for (const [i,key] of flags.entries()) if (options?.[key]) mask |= 1 << i;
      native(element, "validity", mask, message, anchor);
    }
    checkValidity() { return native(requireControl(this), "check"); }
    reportValidity() { return native(requireControl(this), "check"); }
  }

  // Accessibility defaults do not become author attributes. The same
  // element can override them with its own ARIA content attributes.
  const names = ["role", ...("Atomic AutoComplete BrailleLabel BrailleRoleDescription Busy Checked ColCount " +
    "ColIndex ColIndexText ColSpan Current Description Disabled Expanded HasPopup Hidden Invalid KeyShortcuts " +
    "Label Level Live Modal MultiLine MultiSelectable Orientation Placeholder PosInSet Pressed ReadOnly " +
    "Relevant Required RoleDescription RowCount RowIndex RowIndexText RowSpan Selected SetSize Sort ValueMax " +
    "ValueMin ValueNow ValueText").split(" ").map(name => "aria"+name)];
  for (const name of names) {
    Object.defineProperty(ElementInternals.prototype, name, {
      enumerable: true, configurable: true,
      get() { host(this); return metadata.get(this).defaults.get(name) ?? null; },
      set(v) { host(this); metadata.get(this).defaults.set(name, v == null ? null : String(v)); }
    });
  }

  const relationNames = ["ariaControlsElements","ariaDescribedByElements","ariaDetailsElements",
    "ariaErrorMessageElements","ariaFlowToElements","ariaLabelledByElements","ariaOwnsElements",
    "ariaActiveDescendantElement"];
  for (const name of relationNames) {
    Object.defineProperty(ElementInternals.prototype, name, {
      configurable: true, enumerable: true,
      get() { host(this); return metadata.get(this).defaults.get(name) ?? null; },
      set(value) {
        host(this);
        const element = item => {
          if (!(item instanceof Element)) throw new TypeError("Expected Element");
          return item;
        };
        const next = value == null ? null : name.endsWith("Elements")
          ? Object.freeze(Array.from(value, element)) : element(value);
        metadata.get(this).defaults.set(name, next);
      }
    });
  }
  function attach(element) {
    const form = native(element, "attach");
    const obj = Object.create(ElementInternals.prototype);
    const states = Object.create(CustomStateSet.prototype);
    hosts.set(obj, element);
    hosts.set(states, element);
    contents.set(states, new Set());
    metadata.set(obj, {states, form, defaults:new Map()});
    return obj;
  }
  return {ElementInternals, CustomStateSet, attach};
})
