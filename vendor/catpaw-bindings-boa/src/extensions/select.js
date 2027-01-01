(proto, name, owner) => {
  const method = (key, value) => Object.defineProperty(proto, key, {
    configurable: true, enumerable: true, writable: true, value,
  });
  if (name === "HTMLSelectElement") {
    for (const key of ["options", "selectedOptions"]) {
      const desc = Object.getOwnPropertyDescriptor(proto, key);
      const lists = new WeakMap();
      const property = {
        get [key]() {
          if (!lists.has(this)) lists.set(this, desc.get.call(this));
          return lists.get(this);
        },
      };
      Object.defineProperty(proto,key,{...desc,get:Object.getOwnPropertyDescriptor(property,key).get});
    }
    method("namedItem", function namedItem(name) {
      if (!arguments.length) throw new TypeError("A name is required");
      return this.options.namedItem(name);
    });
    if (!proto[Symbol.iterator]) Object.defineProperty(proto, Symbol.iterator, {
      configurable: true, writable: true, value: Array.prototype.values,
    });
    return;
  }
  for (const key of ["length", "selectedIndex"]) {
    const property = {
      get [key]() { return owner(this)[key]; },
      set [key](value) { owner(this)[key] = value; },
    };
    Object.defineProperty(proto,key,Object.getOwnPropertyDescriptor(property,key));
  }
  method("add", function add(element, ...rest) {
    if (!arguments.length) throw new TypeError("An option or optgroup is required");
    return owner(this).add(element, ...rest);
  });
  method("remove", function remove(index) {
    if (!arguments.length) throw new TypeError("An option index is required");
    owner(this).remove(index | 0);
  });
};
