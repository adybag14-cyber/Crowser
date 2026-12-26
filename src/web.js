// DOM and Web IDL members missing from the embedded engine. These additions
// stay within the document realm and never receive bindings to host services.
(() => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable: true, get, set });
  };
  const reflect = (prototype, name, attr = name) => {
    define(
      prototype,
      name,
      function () {
        return this.getAttribute(attr) ?? "";
      },
      function (value) {
        this.setAttribute(attr, String(value));
      },
    );
  };
  reflect(HTMLElement.prototype, "contentEditable", "contenteditable");
  define(HTMLElement.prototype, "isContentEditable", function () {
    const a = this.closest("[contenteditable]");
    return !!a && a.getAttribute("contenteditable").toLowerCase() !== "false";
  });
  if (!globalThis.visualViewport) {
    const viewport = new EventTarget();
    const fields = {
      width: () => innerWidth,
      height: () => innerHeight,
      pageLeft: () => scrollX,
      pageTop: () => scrollY,
      offsetLeft: () => 0,
      offsetTop: () => 0,
      scale: () => 1,
    };
    for (const [name, get] of Object.entries(fields)) define(viewport, name, get);
    define(globalThis, "visualViewport", () => viewport);
  }
  const match = globalThis.matchMedia?.bind(globalThis);
  const device = {};
  if (match) {
    globalThis.matchMedia = (query) => {
      const result = match(query),
        q = String(query).toLowerCase().replace(/\s/g, "");
      const entries = {
        "(prefers-color-scheme:dark)": device.dark,
        "(prefers-color-scheme:light)": !device.dark,
        "(prefers-reduced-motion:reduce)": device.reduce,
        "(prefers-reduced-motion:no-preference)": !device.reduce,
        print: device.print,
        screen: !device.print,
      };
      if (Object.hasOwn(entries, q)) {
        try {
          Object.defineProperty(result, "matches", { configurable: true, value: !!entries[q] });
        } catch {}
      }
      return result;
    };
  }
  const override = (target, name, value) => {
    if (value !== undefined && value !== null) {
      try {
        Object.defineProperty(target, name, { value, configurable: true });
      } catch {}
    }
  };
  Object.defineProperty(globalThis, "__crowserDevice", {
    value: (options) => {
      const resized =
        options.width && (options.width !== innerWidth || options.height !== innerHeight);
      Object.assign(device, options);
      override(window, "innerWidth", options.width);
      override(window, "innerHeight", options.height);
      override(window, "devicePixelRatio", options.scale);
      if (window.screen) {
        override(screen, "width", options.screenWidth ?? options.width);
        override(screen, "height", options.screenHeight ?? options.height);
      }
      override(navigator, "maxTouchPoints", options.touches);
      if (resized) {
        dispatchEvent(new Event("resize"));
        visualViewport?.dispatchEvent(new Event("resize"));
      }
    },
  });
})();
