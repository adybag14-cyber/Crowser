(key, value) => {
  if (key === "clientHints") {
    if (!value) {
      delete navigator.userAgentData;
      return;
    }
    const {brands = [], mobile = false, platform = ""} = value;
    const toJSON = () => ({brands, mobile, platform});
    const data = {...toJSON(), toJSON, async getHighEntropyValues(keys) {
      const result = toJSON();
      for (const name of keys) {
        if (Object.hasOwn(value, name)) result[name] = value[name];
      }
      return result;
    }};
    Object.defineProperty(navigator, "userAgentData", {value: data, configurable: true});
  } else if (key === "features") {
    const original = matchMedia.original || matchMedia;
    const query = function (text) {
      const result = original.call(window, text);
      const m = /^\s*\(\s*([\w-]+)\s*:\s*([\w-]+)\s*\)\s*$/i.exec(text);
      if (m && value?.[m[1]] != null) {
        Object.defineProperty(result, "matches", {
          configurable: true, value: String(value[m[1]]) === m[2]
        });
      }
      return result;
    };
    query.original = original;
    window.matchMedia = value ? query : original;
  } else if (window.screen) {
    const orientation = screen.orientation || new EventTarget();
    if (!screen.orientation)
      Object.defineProperty(screen, "orientation", {value: orientation, configurable: true});
    if (!value) {
      Object.defineProperties(orientation, {
        type: {configurable: true, value: screen.width >= screen.height ? "landscape-primary" : "portrait-primary"},
        angle: {configurable: true, value: 0}
      });
    } else {
      const angles = value.natural === "portrait"
        ? ["portrait-primary","landscape-primary","portrait-secondary","landscape-secondary"]
        : ["landscape-primary","portrait-primary","landscape-secondary","portrait-secondary"];
      Object.defineProperties(orientation, {
        type: {configurable: true, value: value.type},
        angle: {configurable: true, value: angles.indexOf(value.type) * 90}
      });
    }
    orientation.dispatchEvent(new Event("change"));
  }
}
