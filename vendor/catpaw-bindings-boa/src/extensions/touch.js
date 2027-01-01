(() => {
  "use strict";
  const data = new WeakMap(), lists = new WeakMap(), events = new WeakMap();
  const axes = ["clientX","clientY","screenX","screenY","pageX","pageY"];
  const floats = ["radiusX","radiusY","rotationAngle","force","altitudeAngle","azimuthAngle"];
  const modifiers = ["altKey","metaKey","ctrlKey","shiftKey"];
  const groups = ["touches","targetTouches","changedTouches"];
  function invalid() { throw new TypeError("Invalid touch data"); }
  function fields(C,slots,names) {
    for (const name of names) Object.defineProperties(C.prototype,Object.getOwnPropertyDescriptors({
      get [name]() { return (slots.get(this) || invalid())[name]; }
    }));
    Object.defineProperty(C.prototype,Symbol.toStringTag,{value:C.name,configurable:true});
  }
  class Touch {
    constructor(init) {
      if (init?.identifier === undefined || !(init.target instanceof EventTarget)) invalid();
      const point = {identifier:init.identifier|0,target:init.target,
        touchType:init.touchType === undefined ? "direct" : String(init.touchType)};
      if (!["direct","stylus"].includes(point.touchType)) invalid();
      for (const key of axes.concat(floats)) {
        const n = init[key] === undefined ? 0 : +init[key];
        point[key] = floats.includes(key) ? Math.fround(n) : n;
        if (!Number.isFinite(point[key])) invalid();
      }
      data.set(this,point);
    }
  }
  fields(Touch,data,["identifier","target","touchType",...axes,...floats]);

  class TouchList {
    constructor() { throw new TypeError("Illegal constructor"); }
    item(index) {
      if (!arguments.length) invalid();
      return (lists.get(this) || invalid())[index>>>0] ?? null;
    }
    [Symbol.iterator]() { return (lists.get(this) || invalid()).values(); }
  }
  fields(TouchList,lists,["length"]);
  Object.defineProperty(TouchList.prototype,"item",{enumerable:true});
  function list(input = []) {
    if (typeof input?.[Symbol.iterator] !== "function") invalid();
    const array = Array.from(input), result = Object.create(TouchList.prototype);
    array.forEach((point,index) => {
      if (!data.has(point)) invalid();
      Object.defineProperty(result,index,{value:point,enumerable:true,configurable:true});
    });
    lists.set(result,array);
    return result;
  }
  class TouchEvent extends UIEvent {
    constructor(type,init = {}) {
      if (!arguments.length) invalid();
      super(type,init);
      const state = {};
      for (const key of groups) state[key] = list(init?.[key]);
      for (const key of modifiers) state[key] = !!init?.[key];
      events.set(this,state);
    }
    getModifierState(key) {
      if (!arguments.length) invalid();
      const state = events.get(this) || invalid();
      return !!state[({Alt:"altKey",Meta:"metaKey",Control:"ctrlKey",Shift:"shiftKey"})[key]];
    }
  }
  fields(TouchEvent,events,groups.concat(modifiers));
  Object.defineProperty(TouchEvent.prototype,"getModifierState",{enumerable:true});
  for (const C of [Touch,TouchList]) Object.defineProperty(globalThis,C.name,{
    value:C,writable:true,configurable:true
  });
  // Compatibility touch events are derived only from device pointer
  // input. A contact keeps its initial target through moves and release.
  const contacts = new Map();
  const phases = {pointerdown:"touchstart",pointermove:"touchmove",pointerup:"touchend",pointercancel:"touchcancel"};
  function contact(event) {
    if (!event.isTrusted || event.pointerType !== "touch") return;
    const type = phases[event.type], id = event.pointerId;
    if (type !== "touchstart" && !contacts.has(id)) return;
    const target = contacts.get(id)?.target ?? event.target;
    const init = {identifier:id,target,radiusX:event.width/2,radiusY:event.height/2,force:event.pressure};
    for (const key of axes) init[key] = event[key];
    const point = new Touch(init);
    if (type === "touchend" || type === "touchcancel") contacts.delete(id);
    else contacts.set(id,point);
    const touches = Array.from(contacts.values());
    const options = {touches,targetTouches:touches.filter(t=>t.target === target),changedTouches:[point],
      view:window,bubbles:true,composed:true,cancelable:type !== "touchcancel"};
    for (const key of modifiers) options[key] = event[key];
    if (!target.dispatchEvent(new TouchEvent(type,options))) event.preventDefault();
  }
  for (const phase of Object.keys(phases)) addEventListener(phase,contact,{capture:true,passive:false});
  return TouchEvent;
})()
