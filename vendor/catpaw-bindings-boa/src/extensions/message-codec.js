(DOMException, objectToString, errors) => {
  "use strict";
  // Only the record graph and raw byte payloads cross an engine boundary.
  // Keep one record per object; references use indexes even for cycles.
  const typed = {
    Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array,
    Int32Array, Uint32Array, BigInt64Array, BigUint64Array, Float32Array, Float64Array,
  };
  if (typeof Float16Array === "function") typed.Float16Array = Float16Array;
  const fail = () => { throw new DOMException("The value could not be cloned", "DataCloneError"); };
  function encode(value) {
    const records = [], queue = [], objects = new Map(), bytes = [];
    function ref(item) {
      if (item === null || typeof item === "boolean" || typeof item === "string") return item;
      switch (typeof item) {
        case "number": return Object.is(item, -0) ? ["n", "-0"] :
          Number.isFinite(item) ? item : ["n", String(item)];
        case "bigint": return ["b", String(item)];
        case "undefined": return ["u"];
        case "object": break;
        default: fail();
      }
      if (!objects.has(item)) {
        objects.set(item, queue.length);
        queue.push(item);
      }
      return ["ref", objects.get(item)];
    }
    const root = ref(value);
    for (let i = 0; i < queue.length; i++) {
      const item = queue[i];
      const kind = objectToString.call(item).slice(8, -1);
      switch (kind) {
        case "Object": case "Array": {
          const entries = [];
          const length = kind === "Array" ? item.length : 0;
          for (const key of Object.keys(item)) {
            if (Object.hasOwn(item, key)) entries.push([key, ref(item[key])]);
          }
          records.push([kind, entries, length]);
          break;
        }
        case "Map": {
          const entries = [];
          for (const [key, val] of Map.prototype.entries.call(item)) entries.push([ref(key), ref(val)]);
          records.push([kind, entries]);
          break;
        }
        case "Set": {
          const entries = [];
          for (const val of Set.prototype.values.call(item)) entries.push(ref(val));
          records.push([kind, entries]);
          break;
        }
        case "Boolean": case "Number": case "String": case "BigInt":
          records.push(["box", ref(item.valueOf())]); break;
        case "Date": records.push([kind, ref(Date.prototype.getTime.call(item))]); break;
        case "RegExp": records.push([kind, item.source, item.flags]); break;
        case "Error":
          records.push([kind, item.name, String(item.message),
            Object.hasOwn(item, "cause") ? ref(item.cause) : null,
            Object.hasOwn(item, "cause"), typeof item.stack === "string" ? item.stack : null]);
          break;
        case "DOMException": records.push([kind, item.message, item.name]); break;
        case "ArrayBuffer":
          if (item.detached) fail();
          records.push([kind, bytes.push(item) - 1, item.resizable ? item.maxByteLength : null]);
          break;
        case "Blob": case "File":
          records.push([kind, bytes.push(item) - 1, item.type, item.name, item.lastModified]);
          break;
        default:
          if (!ArrayBuffer.isView(item) || (kind !== "DataView" && !Object.hasOwn(typed, kind))) fail();
          records.push(["view", ref(item.buffer), kind, item.byteOffset,
            kind === "DataView" ? item.byteLength : item.length]);
      }
    }
    return [[root, records], bytes];
  }

  function decode(packet, bytes) {
    const [root, records] = packet;
    const objects = new Array(records.length);
    function deref(v) {
      if (!Array.isArray(v)) return v;
      switch (v[0]) {
        case "ref": return objects[v[1]];
        case "b": return BigInt(v[1]);
        case "n": return Number(v[1]);
        case "u": return undefined;
        default: fail();
      }
    }
    // Allocate objects first, then views on the existing buffers, then
    // populate properties and collection entries in insertion order.
    for (let i = 0; i < records.length; i++) {
      const [kind, a, b, c, d] = records[i];
      switch (kind) {
        case "Object": objects[i] = {}; break;
        case "Array": objects[i] = new Array(b); break;
        case "Map": objects[i] = new Map(); break;
        case "Set": objects[i] = new Set(); break;
        case "box": objects[i] = Object(deref(a)); break;
        case "Date": objects[i] = new Date(deref(a)); break;
        case "RegExp": objects[i] = new RegExp(a,b); break;
        case "Error": {
          const Ctor = Object.hasOwn(errors, a) ? errors[a] : Error;
          objects[i] = new Ctor(b); break;
        }
        case "DOMException": objects[i] = new DOMException(a,b); break;
        case "ArrayBuffer": {
          const data = bytes[a];
          if (b === null) objects[i] = data;
          else {
            const buffer = new ArrayBuffer(data.byteLength, {maxByteLength:b});
            new Uint8Array(buffer).set(new Uint8Array(data));
            objects[i] = buffer;
          }
          break;
        }
        case "Blob": objects[i] = new Blob([bytes[a]], {type:b}); break;
        case "File": objects[i] = new File([bytes[a]], c, {type:b, lastModified:d}); break;
        case "view": break;
        default: fail();
      }
    }
    for (let i = 0; i < records.length; i++) {
      const [kind, buffer, type, offset, length] = records[i];
      if (kind !== "view") continue;
      if (type !== "DataView" && !Object.hasOwn(typed, type)) fail();
      const Ctor = type === "DataView" ? DataView : typed[type];
      objects[i] = new Ctor(deref(buffer), offset, length);
    }
    for (let i = 0; i < records.length; i++) {
      const [kind, entries, , cause, hasCause, stack] = records[i], result = objects[i];
      if (kind === "Object" || kind === "Array") {
        for (const [key, val] of entries) Object.defineProperty(result, key, {
          value: deref(val), enumerable: true, configurable: true, writable: true,
        });
      } else if (kind === "Map") {
        for (const [key, val] of entries) result.set(deref(key), deref(val));
      } else if (kind === "Set") {
        for (const val of entries) result.add(deref(val));
      } else if (kind === "Error") {
        if (hasCause) Object.defineProperty(result, "cause", {value:deref(cause), writable:true, configurable:true});
        if (stack !== null) Object.defineProperty(result, "stack", {value:stack, writable:true, configurable:true});
      }
    }
    return deref(root);
  }
  return { encode, decode };
};
