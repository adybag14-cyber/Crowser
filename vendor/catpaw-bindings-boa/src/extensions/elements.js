// These DOM methods are used by scripting and automation. Keep their
// implementation local to the element's realm and resolve it on first use.
(() => {
  function state(element) {
    const value = element.getAttribute("contenteditable")?.toLowerCase();
    if (value === "" || value === "true") return "true";
    if (value === "false" || value === "plaintext-only") return value;
    return "inherit";
  }
  return {
    editable() {
      return state(this);
    },
    setEditable(value) {
      const text = String(value).toLowerCase();
      if (text === "inherit") this.removeAttribute("contenteditable");
      else if (["true", "false", "plaintext-only"].includes(text))
        this.setAttribute("contenteditable", text);
      else throw new DOMException("Invalid contentEditable value", "SyntaxError");
    },
    isEditable() {
      for (let element = this; element; element = element.parentElement) {
        const value = state(element);
        if (value !== "inherit") return value !== "false";
      }
      return this.ownerDocument?.designMode === "on";
    },
    visible(options = {}) {
      if (!this.isConnected || !this.getClientRects().length) return false;
      if ((options.visibilityProperty || options.checkVisibilityCSS) &&
          getComputedStyle(this).visibility !== "visible") return false;
      for (let e = this; e; e = e.parentElement) {
        const style = getComputedStyle(e);
        if (style.display === "none" || style.contentVisibility === "hidden") return false;
        if ((options.opacityProperty || options.checkOpacity) && style.opacity === "0") return false;
      }
      return true;
    },
  };
})();
