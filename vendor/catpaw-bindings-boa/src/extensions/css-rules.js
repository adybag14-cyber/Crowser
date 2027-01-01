(Grouping, condition, media, Rule, counter, keyframe, property, Declaration, imported) => {
  // Font faces can also be requested independently of the grouping rules.
  if (!Grouping) return fontFaceClass(condition, media, Rule);
  // Resolve the lazy interface before the native rule wrapper looks up
  // prototypes. Reading a descriptor avoids invoking author accessors.
  Object.getOwnPropertyDescriptor(globalThis, "CSSFontFaceDescriptors");
  Object.getOwnPropertyDescriptor(globalThis, "CSSFontFaceRule");

  function fontFaceClass(Base, Style, descriptor) {
    const owners = new WeakMap(), cache = new WeakMap();
    const owner = style => {
      const rule = owners.get(style);
      if (!rule) throw new TypeError("Illegal invocation");
      return rule;
    };
    class CSSFontFaceDescriptors extends Style {}
    const proto = CSSFontFaceDescriptors.prototype;
    Object.defineProperty(proto, Symbol.toStringTag, {value:"CSSFontFaceDescriptors", configurable:true});
    Object.defineProperties(proto, Object.getOwnPropertyDescriptors({
      get parentRule() { return owner(this); },
      get cssText() { return descriptor(owner(this), "cssText"); },
      set cssText(value) { descriptor(owner(this), "cssText", value == null ? "" : value); },
      get length() { return +descriptor(owner(this), "length"); },
      item(index) {
        if (!arguments.length) throw new TypeError("Missing index");
        return descriptor(owner(this), "item:" + (index >>> 0));
      },
      getPropertyPriority(name) {
        owner(this);
        if (!arguments.length) throw new TypeError("Missing name");
        return "";
      },
      getPropertyValue(name) {
        if (!arguments.length) throw new TypeError("Missing name");
        return descriptor(owner(this), propertyName(name));
      },
      setProperty(name, value, priority = "") {
        if (arguments.length < 2) throw new TypeError("Missing descriptor value");
        const rule = owner(this), key = propertyName(name);
        const css = value == null ? "" : String(value);
        if (css && priority != null && String(priority)) return;
        descriptor(rule, key, css);
      },
      removeProperty(name) {
        if (!arguments.length) throw new TypeError("Missing name");
        return descriptor(owner(this), propertyName(name), "");
      }
    }));
    function propertyName(name) {
      const key = String(name);
      return /^[a-zA-Z-]+$/.test(key) && key !== "length" && key !== "cssText" ? key : "";
    }
    for (const name of ["font-family","src","font-style","font-weight","font-stretch",
        "font-width","font-display","unicode-range","font-feature-settings","font-variation-settings",
        "font-language-override","ascent-override","descent-override","line-gap-override","size-adjust"]) {
      const camel = name.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      for (const key of new Set([name, camel])) {
        Object.defineProperties(proto, Object.getOwnPropertyDescriptors({
          get [key]() { return descriptor(owner(this), name); },
          set [key](value) { descriptor(owner(this), name, value == null ? "" : value); }
        }));
      }
    }
    class CSSFontFaceRule extends Base {
      get style() {
        if (!cache.has(this)) {
          descriptor(this, "length");
          const style = new Proxy(Object.create(proto), {
            get(target, key, receiver) {
              if (typeof key === "string" && String(key >>> 0) === key)
                return descriptor(owner(receiver), "item:" + key) || undefined;
              return Reflect.get(target, key, receiver);
            }
          });
          owners.set(style, this);
          cache.set(this, style);
        }
        return cache.get(this);
      }
      set style(value) { this.style.cssText = value; }
    }
    Object.defineProperty(CSSFontFaceRule.prototype, "style", {enumerable:true});
    Object.defineProperty(CSSFontFaceRule.prototype, Symbol.toStringTag,
      {value:"CSSFontFaceRule", configurable:true});
    return {CSSFontFaceRule, CSSFontFaceDescriptors};
  }

  class CSSImportRule extends Rule {
    get href() { return imported(this, "href"); }
    get media() { return imported(this, "media"); }
    set media(value) { this.media.mediaText = value; }
    get layerName() { return imported(this, "layerName"); }
    get supportsText() { return imported(this, "supportsText"); }
    get styleSheet() { return imported(this, "styleSheet"); }
  }
  let transitionTypes;
  class CSSViewTransitionRule extends Rule {
    get navigation() { return keyframe(this, "navigation"); }
    get types() {
      transitionTypes ??= new WeakMap();
      if (!transitionTypes.has(this)) transitionTypes.set(this, Object.freeze(keyframe(this, "types")));
      return transitionTypes.get(this);
    }
  }
  for (const key of ["navigation", "types"])
    Object.defineProperty(CSSViewTransitionRule.prototype, key, {enumerable: true});
  class CSSPropertyRule extends Rule {
    get name() { return property(this, "name"); }
    get syntax() { return property(this, "syntax"); }
    get inherits() { return property(this, "inherits"); }
    get initialValue() { return property(this, "initialValue"); }
  }
  const lists = new WeakMap(), styles = new WeakMap();
  class CSSPageRule extends Grouping {
    get selectorText() { return keyframe(this, "page-selector"); }
    set selectorText(value) { keyframe(this, "page-selector", value); }
    get style() {
      if (!styles.has(this)) styles.set(this, keyframe(this, "style"));
      return styles.get(this);
    }
    set style(value) { this.style.cssText = value; }
  }
  class CSSPositionTryDescriptors extends Declaration {}
  const properties = ["top", "right", "bottom", "left", "margin", "inset",
    "place-self", "align-self", "justify-self", "position-anchor", "position-area"];
  for (const side of ["top", "right", "bottom", "left"]) properties.push("margin-" + side);
  for (const axis of ["block", "inline"]) {
    for (const prop of ["margin", "inset"]) {
      const key = prop + "-" + axis;
      properties.push(key, key + "-start", key + "-end");
    }
  }
  for (const size of ["width", "height", "block-size", "inline-size"]) {
    properties.push(size, "min-" + size, "max-" + size);
  }
  for (const css of properties) {
    const camel = css.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    for (const key of new Set([css, camel])) {
      Object.defineProperties(CSSPositionTryDescriptors.prototype, Object.getOwnPropertyDescriptors({
        get [key]() { return this.getPropertyValue(css); },
        set [key](value) { this.setProperty(css, value == null ? "" : String(value)); },
      }));
    }
  }
  class CSSPositionTryRule extends Rule {
    get name() { return keyframe(this, "try-name"); }
    get style() {
      if (!styles.has(this)) {
        const declarations = keyframe(this, "try-style");
        Object.setPrototypeOf(declarations, CSSPositionTryDescriptors.prototype);
        styles.set(this, declarations);
      }
      return styles.get(this);
    }
    set style(value) { this.style.cssText = String(value); }
  }
  for (const key of ["name", "style"])
    Object.defineProperty(CSSPositionTryRule.prototype, key, {enumerable: true});
  class CSSKeyframesRule extends Rule {
    get name() { return keyframe(this, "name"); }
    set name(value) { keyframe(this, "name", String(value)); }
    get cssRules() {
      if (!lists.has(this)) lists.set(this, keyframe(this, "rules"));
      return lists.get(this);
    }
    get length() { return this.cssRules.length; }
    appendRule(rule) {
      if (!arguments.length) throw new TypeError("Expected a keyframe rule");
      keyframe(this, "append", String(rule));
    }
    deleteRule(key) {
      if (!arguments.length) throw new TypeError("Expected a keyframe selector");
      keyframe(this, "delete", String(key));
    }
    findRule(key) {
      if (!arguments.length) throw new TypeError("Expected a keyframe selector");
      return keyframe(this, "find", String(key));
    }
  }
  class CSSKeyframeRule extends Rule {
    get keyText() { return keyframe(this, "selector"); }
    set keyText(value) { keyframe(this, "selector", String(value)); }
    get style() {
      if (!styles.has(this)) styles.set(this, keyframe(this, "style"));
      return styles.get(this);
    }
    set style(value) { this.style.cssText = String(value); }
  }
  class CSSCounterStyleRule extends Rule {}
  for (const key of ["name", "system", "symbols", "additiveSymbols", "negative", "prefix",
                     "suffix", "range", "pad", "fallback", "speakAs"]) {
    Object.defineProperty(CSSCounterStyleRule.prototype, key, {
      configurable: true, enumerable: true,
      get() { return counter(this, key); },
      set(value) { counter(this, key, value); },
    });
  }
  class CSSConditionRule extends Grouping {
    get conditionText() { return condition(this); }
  }
  class CSSMediaRule extends CSSConditionRule {
    get media() { return media(this); }
    set media(value) { media(this).mediaText = value; }
  }
  class CSSSupportsRule extends CSSConditionRule {}
  class CSSContainerRule extends CSSConditionRule {
    get containerName() {
      const part = this.conditionText.split(/\s+/, 1)[0];
      return part.includes("(") || part === "not" ? "" : part;
    }
    get containerQuery() {
      return this.conditionText.slice(this.containerName.length).trim();
    }
  }
  class CSSLayerBlockRule extends Grouping {
    get name() { return condition(this); }
  }
  class CSSScopeRule extends Grouping {
    get start() { return condition(this, false); }
    get end() { return condition(this, true); }
  }
  class CSSStartingStyleRule extends Grouping {}
  const classes = { CSSImportRule, CSSPageRule, CSSViewTransitionRule, CSSPositionTryRule, CSSPositionTryDescriptors, CSSPropertyRule, CSSKeyframesRule, CSSKeyframeRule, CSSCounterStyleRule, CSSConditionRule, CSSMediaRule, CSSSupportsRule, CSSContainerRule,
    CSSLayerBlockRule, CSSScopeRule, CSSStartingStyleRule };
  for (const [name, ctor] of Object.entries(classes)) {
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, {value:name, configurable:true});
  }
  return classes;
};
