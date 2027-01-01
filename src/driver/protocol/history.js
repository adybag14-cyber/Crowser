// Collect committed changes in order. In opaque documents the Navigation
// API has no current entry, so observe successful History method calls there.
() => {
  const key = Symbol.for("crowser.webdriver.historyChanges");
  if (window[key]) { window[key](); return; }
  const changes = [];
  const record = fragment => {
    if (changes.length < 1024) changes.push({url:location.href, fragment});
  };
  if (window.navigation?.currentEntry) {
    let fragment = false;
    navigation.addEventListener("navigate", e => { fragment = e.hashChange; });
    navigation.addEventListener("currententrychange", () => {
      record(fragment);
      fragment = false;
    });
  } else {
    for (const key of ["pushState","replaceState"]) {
      const original = history[key];
      Reflect.defineProperty(history, key, {
        configurable:true, writable:true,
        value:function(...args) {
          const result = Reflect.apply(original, this, args);
          record(false);
          return result;
        }
      });
    }
  }
  Reflect.defineProperty(window, key, {configurable:true, value:()=>JSON.stringify(changes.splice(0))});
}
