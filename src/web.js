// DOM and Web IDL members missing from the embedded engine. These additions
// stay within the document realm and never receive bindings to host services.
(() => {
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
