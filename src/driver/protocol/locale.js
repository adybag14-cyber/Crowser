// ICU data can be shared by a language and its default region. Preserve
// the canonical locale selected at construction even when the formatter
// internally resolves it to the shorter data locale.
(locale, defaultZone, sandbox = false) => {
  const key = Symbol.for("crowser.webdriver.locale");
  const canonical = locale && new Intl.Locale(locale).baseName;
  if (Intl[key]) return Intl[key](canonical, defaultZone);
  if (!canonical && !defaultZone) return;
  let current, zone;
  function update(language, timeZone) {
    current = language;
    zone = timeZone;
    if (!sandbox) return;
    for (const name of ["language", "languages"]) {
      if (!language) Reflect.deleteProperty(navigator, name);
      else Reflect.defineProperty(navigator, name, {configurable:true,
        value:name === "language" ? language : Object.freeze([language])});
    }
  }
  update(canonical, defaultZone);
  for (const name of ["DateTimeFormat","NumberFormat","Collator","PluralRules",
                      "ListFormat","RelativeTimeFormat","DisplayNames","Segmenter"]) {
    const original = Intl[name];
    if (!original) continue;
    const selected = new WeakMap();
    const invoke = (call, args) => {
      const language = args[0] === undefined && current;
      // Inspector sandboxes have an independent Intl provider. Supply the
      // emulated defaults there without changing explicitly requested ones.
      if (sandbox && language) args[0] = language;
      if (zone && name === "DateTimeFormat" && args[1] !== null) {
        const options = args[1] === undefined ? null : Object(args[1]);
        const requested = options?.timeZone;
        args[1] = Object.create(options, {timeZone:{value:requested === undefined ? zone : requested}});
      }
      const formatter = call();
      if (language) selected.set(formatter, language);
      return formatter;
    };
    const wrapped = new Proxy(original, {
      construct(target, args, newTarget) {
        return invoke(() => Reflect.construct(target, args, newTarget), args);
      },
      apply(target, receiver, args) {
        return invoke(() => Reflect.apply(target, receiver, args), args);
      }
    });
    const proto = original.prototype, resolve = proto.resolvedOptions;
    if (!Reflect.defineProperty(Intl, name, {value:wrapped})) continue;
    Reflect.defineProperty(proto, "constructor", {value:wrapped});
    Reflect.defineProperty(proto, "resolvedOptions", {value:({resolvedOptions() {
      const result = resolve.call(this);
      const language = selected.get(this);
      if (language && (language === result.locale || language.startsWith(result.locale + "-")))
        result.locale = language;
      return result;
    }}).resolvedOptions});
  }
  Reflect.defineProperty(Intl, key, {value:update});
}
