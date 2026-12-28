(Base, Ui, dispatching) => {
  "use strict";
  const values = new WeakMap();
  const text = x => {
    if (typeof x === "symbol") throw new TypeError("Expected a string");
    return String(x);
  };
  const finite = n => {
    const value = +n;
    if (!Number.isFinite(value)) throw new TypeError("Expected a finite number");
    return value;
  };
  const number = n => n == null ? null : finite(n);
  const axes = (o, keys) => {
    if (o == null) return null;
    if (Object(o) !== o) throw new TypeError("Expected an axis dictionary");
    return Object.freeze(Object.fromEntries(keys.map(k => [k, number(o[k])])));
  };
  function setText(event, type, bubbles, cancelable, view, data) {
    const string = data === undefined ? "" : text(data);
    if (dispatching(event)) return;
    Ui.prototype.initUIEvent.call(event, type, bubbles, cancelable, view, 0);
    values.set(event, string);
  }
  class CompositionEvent extends Ui {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("An event type is required");
      super(type, init);
      values.set(this, init?.data === undefined ? "" : text(init.data));
    }
    get data() { return values.get(this) ?? ""; }
    initCompositionEvent(type, bubbles = false, cancelable = false, view = null, data = "") {
      if (!arguments.length) throw new TypeError("An event type is required");
      setText(this,type,bubbles,cancelable,view,data);
    }
  }
  class TextEvent extends Ui {
    constructor() { throw new TypeError("Illegal constructor"); }
    get data() { return values.get(this) ?? ""; }
    initTextEvent(type, bubbles = false, cancelable = false, view = null, data = "") {
      if (!arguments.length) throw new TypeError("An event type is required");
      setText(this,type,bubbles,cancelable,view,data);
    }
  }
  class DeviceMotionEvent extends Base {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("An event type is required");
      super(type, init);
      values.set(this, {
        acceleration: axes(init?.acceleration, ["x","y","z"]),
        gravity: axes(init?.accelerationIncludingGravity, ["x","y","z"]),
        rotation: axes(init?.rotationRate, ["alpha","beta","gamma"]),
        interval: finite(init?.interval ?? 0),
      });
    }
    get acceleration() { return values.get(this)?.acceleration ?? null; }
    get accelerationIncludingGravity() { return values.get(this)?.gravity ?? null; }
    get rotationRate() { return values.get(this)?.rotation ?? null; }
    get interval() { return values.get(this)?.interval ?? 0; }
  }
  class DeviceOrientationEvent extends Base {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("An event type is required");
      super(type, init);
      values.set(this, {
        alpha:number(init?.alpha), beta:number(init?.beta), gamma:number(init?.gamma),
        absolute:Boolean(init?.absolute)
      });
    }
    get alpha() { return values.get(this)?.alpha ?? null; }
    get beta() { return values.get(this)?.beta ?? null; }
    get gamma() { return values.get(this)?.gamma ?? null; }
    get absolute() { return values.get(this)?.absolute ?? false; }
  }
  class GamepadEvent extends Base {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("An event type is required");
      super(type, init);
      if (init?.gamepad != null) throw new TypeError("Expected a connected gamepad");
    }
    get gamepad() { return null; }
  }
  const classes = {CompositionEvent, TextEvent, DeviceOrientationEvent, DeviceMotionEvent, GamepadEvent};
  for (const [name, ctor] of Object.entries(classes)) {
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:name,configurable:true});
  }
  return classes;
}
