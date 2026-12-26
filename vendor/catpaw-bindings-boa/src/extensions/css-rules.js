(Grouping, condition, media) => {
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
  class CSSScopeRule extends Grouping {}
  class CSSStartingStyleRule extends Grouping {}
  const classes = { CSSConditionRule, CSSMediaRule, CSSSupportsRule, CSSContainerRule,
    CSSLayerBlockRule, CSSScopeRule, CSSStartingStyleRule };
  for (const [name, ctor] of Object.entries(classes)) {
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, {value:name, configurable:true});
  }
  return classes;
};
