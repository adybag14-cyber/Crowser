(Grouping, condition, media, Rule, counter) => {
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
  const classes = { CSSCounterStyleRule, CSSConditionRule, CSSMediaRule, CSSSupportsRule, CSSContainerRule,
    CSSLayerBlockRule, CSSScopeRule, CSSStartingStyleRule };
  for (const [name, ctor] of Object.entries(classes)) {
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, {value:name, configurable:true});
  }
  return classes;
};
