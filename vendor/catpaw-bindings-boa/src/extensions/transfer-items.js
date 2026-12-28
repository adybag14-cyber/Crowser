(changeFiles => {
  "use strict";
  const adapters = new WeakMap(), lists = new WeakMap(), items = new WeakMap();
  const token = {};
  function state(map, object) {
    const value = map.get(object);
    if (!value) throw new TypeError("Illegal invocation");
    return value;
  }
  function entry(owner, kind, type, file) {
    const item = new DataTransferItem(token);
    items.set(item, {owner, kind, type, file});
    return item;
  }
  function refresh(owner) {
    const transfer = owner.transfer;
    const names = Array.from(transfer.types).filter(type => type !== "Files");
    const files = Array.from(transfer.files);
    const keep = [];
    for (const item of owner.order) {
      const value = items.get(item);
      const inList = value.kind === "file" ? files : names;
      const at = inList.indexOf(value.kind === "file" ? value.file : value.type);
      if (at < 0) value.owner = null;
      else {
        keep.push(item);
        inList.splice(at, 1);
      }
    }
    for (const name of names) keep.push(entry(owner, "string", name, null));
    for (const file of files) keep.push(entry(owner, "file", file.type, file));
    owner.order = keep;
    return keep;
  }
  class DataTransferItem {
    constructor(key) {
      if (key !== token) throw new TypeError("Illegal constructor");
    }
    get kind() {
      const item = state(items, this);
      if (item.owner) refresh(item.owner);
      return item.owner ? item.kind : "";
    }
    get type() {
      const item = state(items, this);
      if (item.owner) refresh(item.owner);
      return item.owner ? item.type : "";
    }
    getAsFile() {
      const item = state(items, this);
      if (item.owner) refresh(item.owner);
      return item.owner ? item.file : null;
    }
    getAsString(callback) {
      const item = state(items, this);
      if (item.owner) refresh(item.owner);
      if (!item.owner || item.kind !== "string" || callback == null) return;
      if (typeof callback !== "function") throw new TypeError("A callback is required");
      const value = item.owner.transfer.getData(item.type);
      setTimeout(() => callback(value), 0);
    }
    get [Symbol.toStringTag]() { return "DataTransferItem"; }
  }
  class DataTransferItemList {
    constructor(key) {
      if (key !== token) throw new TypeError("Illegal constructor");
    }
    get length() { return refresh(state(lists, this)).length; }
    add(data, type) {
      const owner = state(lists, this);
      if (!arguments.length) throw new TypeError("Missing argument");
      const transfer = owner.transfer;
      if (!changeFiles(transfer)) return null;
      const entries = refresh(owner);
      if (arguments.length === 1) {
        const files = Array.from(transfer.files);
        files.push(data);
        if (!changeFiles(transfer, files)) return null;
      } else {
        data = String(data);
        type = String(type).replace(/[A-Z]/g, letter => letter.toLowerCase());
        if (entries.some(item => item.kind === "string" && item.type === type))
          throw new DOMException("Item with that type already exists", "NotSupportedError");
        transfer.setData(type, data);
      }
      const next = refresh(owner);
      return next[next.length-1] || null;
    }
    remove(index) {
      const owner = state(lists, this);
      if (!arguments.length) throw new TypeError("Missing index");
      const transfer = owner.transfer;
      if (!changeFiles(transfer)) throw new DOMException("Read-only drag data", "InvalidStateError");
      const order = refresh(owner);
      const at = index >>> 0, current = order[at];
      if (!current) return;
      const item = items.get(current);
      if (item.kind === "file") {
        const files = order.filter(obj => obj !== current && items.get(obj).kind === "file")
                           .map(obj => items.get(obj).file);
        changeFiles(transfer, files);
      } else transfer.clearData(item.type);
      item.owner = null;
      order.splice(at, 1);
    }
    clear() {
      const owner = state(lists, this);
      if (!changeFiles(owner.transfer, [])) return;
      owner.transfer.clearData();
      refresh(owner);
    }
    *[Symbol.iterator]() {
      for (let i = 0; i < this.length; i++) yield this[i];
    }
    get [Symbol.toStringTag]() { return "DataTransferItemList"; }
  }
  const index = name => typeof name === "string" && /^(0|[1-9][0-9]*)$/.test(name) && Number(name) < 4294967295;
  function list(transfer) {
    if (adapters.has(transfer)) return adapters.get(transfer);
    const owner = {transfer, order: []};
    const proxy = new Proxy(new DataTransferItemList(token), {
      get(target, key, receiver) {
        return index(key) ? refresh(owner)[key] : Reflect.get(target, key, receiver);
      },
      has(target, key) {
        return index(key) ? Number(key) < refresh(owner).length : Reflect.has(target, key);
      },
      getOwnPropertyDescriptor(target, key) {
        if (!index(key)) return Reflect.getOwnPropertyDescriptor(target, key);
        const value = refresh(owner)[key];
        if (value) return {value, writable: false, enumerable: true, configurable: true};
      },
      ownKeys(target) {
        return Object.keys(refresh(owner)).concat(Reflect.ownKeys(target));
      },
      set(target,key,value,receiver) {
        return !index(key) && Reflect.set(target,key,value,receiver);
      }
    });
    lists.set(proxy,owner);
    adapters.set(transfer,proxy);
    return proxy;
  }
  return {DataTransferItem, DataTransferItemList, list};
})
