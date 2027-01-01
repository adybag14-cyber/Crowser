(Grouping, condition, media, Rule, counter, keyframe, property, Declaration, imported) => {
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
      Object.defineProperty(CSSPositionTryDescriptors.prototype, key, {
        configurable: true, enumerable: true,
        get() { return this.getPropertyValue(css); },
        set(value) { this.setProperty(css, value == null ? "" : String(value)); },
      });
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
