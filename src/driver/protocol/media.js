(key, value) => {
  if (key === "screenArea" && window.screen) {
    // Expose the full emulated output area. There is no browser chrome or
    // system taskbar reserving part of the screen in a headless session.
    for (const [prop,dimension] of [["width","width"],["height","height"],
                                    ["availWidth","width"],["availHeight","height"]]) {
      if (value) Reflect.defineProperty(screen,prop,{value:value[dimension],configurable:true});
      else Reflect.deleteProperty(screen,prop);
    }
  } else if (key === "clientHints") {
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
  }
  if (key === "features" || key === "screenArea") {
    const original = matchMedia.original || matchMedia;
    const overrides = {...matchMedia.overrides,[key]:value};
    const query = function (text) {
      const result = original.call(window, text);
      const m = /^\s*\(\s*([\w-]+)\s*:\s*([\w-]+)\s*\)\s*$/i.exec(text);
      if (!m) return result;
      const feature = m[1].toLowerCase(), expected = m[2].toLowerCase();
      let matches;
      const device = /^(?:(min|max)-)?device-(width|height)$/.exec(feature);
      if (device && /^(?:0|[0-9]+px)$/.test(expected)) {
        const actual = screen[device[2]], limit = parseInt(expected,10);
        matches = device[1] === "min" ? actual >= limit :
          device[1] === "max" ? actual <= limit : actual === limit;
      } else if (overrides.features?.[feature] != null) {
        matches = String(overrides.features[feature]) === expected;
      }
      if (matches !== undefined)
        Reflect.defineProperty(result, "matches", {configurable:true,value:matches});
      return result;
    };
    query.original = original;
    query.overrides = overrides;
    window.matchMedia = overrides.features || "screenArea" in overrides ? query : original;
  } else if (key === "screenOrientation" && window.screen) {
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
