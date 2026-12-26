(proto, name) => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable: true, get, set });
  };
  const named = (list) => {
    list.item = (i) => list[i] ?? null;
    list.namedItem = (key) => list.find((e) => e.id === key || e.name === key) ?? null;
    return list;
  };
  define(proto, "labels", function () {
    return named(
      Array.from(this.ownerDocument.querySelectorAll("label")).filter((label) =>
        label.hasAttribute("for") ? label.getAttribute("for") === this.id : label.contains(this),
      ),
    );
  });

  if (name === "HTMLInputElement" || name === "HTMLTextAreaElement") {
    if (proto && !proto.setSelectionRange) {
      const values = new WeakMap();
      const selection = (e) => values.get(e) ?? [e.value.length, e.value.length, "none"];
      for (const [i, prop] of ["selectionStart", "selectionEnd", "selectionDirection"].entries()) {
        define(
          proto,
          prop,
          function () {
            return selection(this)[i];
          },
          function (x) {
            const parts = selection(this);
            parts[i] = x;
            values.set(this, parts);
          },
        );
      }
      proto.setSelectionRange = function (start, end, direction = "none") {
        const stop = Math.max(0, Math.min(this.value.length, Number(end)));
        const parts = [Math.max(0, Math.min(stop, Number(start))), stop, direction];
        values.set(this, parts);
        for (const [i, prop] of [
          "selectionStart",
          "selectionEnd",
          "selectionDirection",
        ].entries()) {
          try {
            this[prop] = parts[i];
          } catch {}
        }
        this.dispatchEvent(new Event("select", { bubbles: true }));
      };
    }
  }
};
