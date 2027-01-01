(handler => {
  "use strict";
  const proto = MathMLElement.prototype;
  for (const key of Object.getOwnPropertyNames(HTMLElement.prototype)) {
    if (!key.startsWith("on")) continue;
    const type = key.slice(2);
    Object.defineProperties(proto,Object.getOwnPropertyDescriptors({
      get [key]() { return handler.call(this,type); },
      set [key](value) { handler.call(this,type,value); }
    }));
  }
})
