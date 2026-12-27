(hit, controlRect) => {
  "use strict";
  const key = Symbol();
  const positions = new WeakMap();
  function state(value) {
    const s = positions.get(value);
    if (!s) throw new TypeError("Illegal invocation");
    return s;
  }
  function collapsed(node, offset) {
    const r = (node.ownerDocument || node).createRange();
    r.setStart(node, offset);
    r.collapse(true);
    return r;
  }
  class CaretPosition {
    constructor(token, parts) {
      if (token !== key) throw new TypeError("Illegal constructor");
      positions.set(this, parts);
    }
    get offsetNode() { return state(this)[0]; }
    get offset() { return state(this)[1]; }
    get [Symbol.toStringTag]() { return "CaretPosition"; }
    getClientRect() {
      const [node, offset] = state(this);
      if (!node.isConnected) return null;
      if (node.localName === "textarea" || node.localName === "input") return controlRect(node, offset);
      if (offset > (node.length ?? node.childNodes.length)) return null;
      return collapsed(node, offset).getBoundingClientRect();
    }
  }
  function position(x, y, options = {}) {
    if (arguments.length < 2) throw new TypeError("Expected two coordinates");
    if (options != null && !["function","object"].includes(typeof options))
      throw new TypeError("Expected a dictionary");
    const result = hit(this, x, y, options?.shadowRoots ?? []);
    return result ? new CaretPosition(key, result) : null;
  }
  function range(x, y) {
    const pos = position.call(this, x, y);
    if (!pos) return null;
    const node = pos.offsetNode;
    if (node.localName === "textarea" || node.localName === "input") {
      const r = this.createRange();
      r.setStartBefore(node);
      r.collapse(true);
      return r;
    }
    return collapsed(node, pos.offset);
  }
  return {CaretPosition, position, range};
}
