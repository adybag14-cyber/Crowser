// DOM and Web IDL members missing from the embedded engine. These additions
// stay within the document realm and never receive bindings to host services.
(() => {
  const match = globalThis.matchMedia?.bind(globalThis);
  const device = {};
  const dateMethods = new Map();
  const dateTime = Date.prototype.getTime;
  let zoneNames;
  function showZoneName(name) {
    if (!name) {
      for (const [key, {original, wrapped}] of dateMethods) {
        if (Date.prototype[key] === wrapped) Date.prototype[key] = original;
      }
      dateMethods.clear();
      zoneNames = null;
      return;
    }
    // Use the same instant as Date, so the displayed name follows DST.
    zoneNames = new Intl.DateTimeFormat("en-US", {timeZone:name, timeZoneName:"long"});
    for (const key of ["toString", "toTimeString"]) {
      if (dateMethods.has(key)) continue;
      const original = Date.prototype[key];
      const wrapped = { [key]() {
        const value = original.call(this), ms = dateTime.call(this);
        if (!Number.isFinite(ms) || !zoneNames) return value;
        const zone = zoneNames.formatToParts(ms).find(part => part.type === "timeZoneName");
        return zone ? value + " (" + zone.value + ")" : value;
      }}[key];
      dateMethods.set(key, {original, wrapped});
      Date.prototype[key] = wrapped;
    }
  }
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
      if (options.timezoneId !== device.timezoneId) showZoneName(options.timezoneId);
      const notify = options.online != null && (device.online ?? true) !== options.online;
      Object.assign(device, options);
      override(navigator, "onLine", options.online);
      if (notify) window.dispatchEvent(new Event(options.online ? "online" : "offline"));
      override(window, "innerWidth", options.width);
      override(window, "innerHeight", options.height);
      override(window, "devicePixelRatio", options.scale);
      if (window.screen) {
        override(screen, "width", options.screenWidth ?? options.width);
        override(screen, "height", options.screenHeight ?? options.height);
      }
      override(navigator, "userAgent", options.userAgent);
      if (options.acceptLanguage) {
        const languages = options.acceptLanguage.split(",").map(s => s.split(";")[0].trim()).filter(Boolean);
        override(navigator, "language", languages[0]);
        override(navigator, "languages", Object.freeze(languages));
      }
      override(navigator, "maxTouchPoints", options.touches);
      if (options.touches != null) {
        for (const kind of ["touchstart", "touchmove", "touchend", "touchcancel"]) {
          const name = "on" + kind;
          if (options.touches && !(name in window)) {
            let handler;
            Object.defineProperty(window, name, {
              get: () => handler ?? null,
              set(value) {
                if (handler) window.removeEventListener(kind, handler);
                handler = typeof value === "function" ? value : null;
                if (handler) window.addEventListener(kind, handler);
              }, configurable: true, enumerable: true,
            });
          } else if (!options.touches && Object.hasOwn(window, name)) {
            window[name] = null;
            delete window[name];
          }
        }
      }
      if (resized) {
        dispatchEvent(new Event("resize"));
        visualViewport?.dispatchEvent(new Event("resize"));
      }
    },
  });
})();
