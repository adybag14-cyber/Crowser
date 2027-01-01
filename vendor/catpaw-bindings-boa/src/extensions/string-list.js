(() => {
  "use strict";
  const data=new WeakMap(), saved=new WeakMap(), key={};
  class DOMStringList {
    constructor(token = undefined, entries = undefined) {
      if (token!==key) throw new TypeError("Illegal constructor");
      data.set(this,entries);
      entries.forEach((value,index)=>Object.defineProperty(this,index,{value,enumerable:true,configurable:true}));
    }
    get length() { return data.get(this).length; }
    item(index) {
      if (arguments.length===0) throw new TypeError("Expected an index");
      return data.get(this)[index>>>0] ?? null;
    }
    contains(value) {
      if (arguments.length===0 || typeof value==="symbol") throw new TypeError("Expected a string");
      return data.get(this).includes(String(value));
    }
    [Symbol.iterator]() {return data.get(this)[Symbol.iterator]();}
  }
  Object.defineProperty(DOMStringList.prototype, Symbol.toStringTag, {value:"DOMStringList",configurable:true});
  for(const prop of ["item","contains","length"]) Object.defineProperty(DOMStringList.prototype,prop,{enumerable:true});
  return {DOMStringList, get(location,entries) {
    const active=entries!==null, existing=saved.get(location);
    if(existing && existing.active===active) return existing.value;
    const value=new DOMStringList(key,entries??[]);
    saved.set(location,{value,active});
    return value;
  }};
})()
