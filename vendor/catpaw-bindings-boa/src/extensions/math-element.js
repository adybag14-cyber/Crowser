(Element, call) => {
  class MathMLElement extends Element {
    constructor() { throw new TypeError("Illegal constructor"); }
    get dataset() { return call(this, "dataset"); }
    get style() { return call(this, "style"); }
    set style(text) { call(this, "style").cssText = text; }
    focus(options = {}) { call(this, "focus", options); }
    blur() { call(this, "blur"); }
    get tabIndex() { return call(this, "tabIndex"); }
    set tabIndex(value) { this.setAttribute("tabindex", value >> 0); }
    get autofocus() { return this.hasAttribute("autofocus"); }
    set autofocus(value) { this.toggleAttribute("autofocus", !!value); }
  }
  Object.defineProperty(MathMLElement.prototype, Symbol.toStringTag,
    {configurable: true, value: "MathMLElement"});
  for (const key of ["dataset","style","focus","blur","tabIndex","autofocus"])
    Object.defineProperty(MathMLElement.prototype,key,{enumerable:true});
  return MathMLElement;
}
