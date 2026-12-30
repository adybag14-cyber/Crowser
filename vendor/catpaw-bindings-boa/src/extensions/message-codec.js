(DOMException, objectToString, errors, unused, pipes, wasm, canvas, files, geometry, _transferable, media) => {
  "use strict";
  // Only the record graph and raw byte payloads cross an engine boundary.
  // Keep one record per object; references use indexes even for cycles.
  const typed = {
    Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array,
    Int32Array, Uint32Array, BigInt64Array, BigUint64Array, Float32Array, Float64Array,
  };
  if (typeof Float16Array === "function") typed.Float16Array = Float16Array;
  const fail = () => { throw new DOMException("The value could not be cloned", "DataCloneError"); };
  // Internal work lists have no inherited indexed setters. Creating
  // or filling a packet must not invoke a setter on a page's prototypes.
  // Only the final decoded Arrays use the receiving realm's Array prototype.
  const workListPrototype = Object.create(null, {
    push:{value:Array.prototype.push},
    [Symbol.iterator]:{value:Array.prototype[Symbol.iterator]},
  });
  const workList = (length=0) => Object.setPrototypeOf(new Array(length), workListPrototype);

  function encode(value, ports, streams) {
    const records = workList(), queue = workList(), objects = new Map(), bytes = workList();
    let hasModule = false,hasFrame=false;
    const handles = new Map();
    for (let i = 0; i < ports.length; ++i) handles.set(ports[i], i);
    const endpoints = new Map(), graphics = new Map(), resources = new Map();
    let nextPort = ports.length;
    for (const stream of streams) {
      const tag=objectToString.call(stream).slice(8,-1);
      if(tag==="AudioData" || tag==="VideoFrame"){
        media("validate",tag,stream);
        resources.set(stream,tag);
        continue;
      }
      if(tag==="OffscreenCanvas" || tag==="ImageBitmap") {
        if(canvas("validate",stream)!==tag) fail();
        const placeholder=tag==="OffscreenCanvas" && canvas("placeholder",stream);
        graphics.set(stream,[tag,placeholder?nextPort++:null]);
        continue;
      }
      const name = pipes.kind(stream);
      if (name === "TransformStream" &&
          (streams.includes(stream.readable) || streams.includes(stream.writable))) fail();
      endpoints.set(stream, [name, nextPort]);
      nextPort += name === "TransformStream" ? 2 : 1;
    }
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
      if (handles.has(item)) return ["port", handles.get(item)];
      if (!objects.has(item)) {
        objects.set(item, queue.length);
        queue.push(item);
      }
      return ["ref", objects.get(item)];
    }
    const root = ref(value);
    for (let i = 0; i < queue.length; i++) {
      const item = queue[i];
      if (endpoints.has(item)) {
        records.push(endpoints.get(item));
        continue;
      }
      const kind = objectToString.call(item).slice(8, -1);
      switch (kind) {
        case "Object": case "Array": {
          const entries = workList();
          const length = kind === "Array" ? item.length : 0;
          for (const key of Object.keys(item)) {
            if (Object.hasOwn(item, key)) entries.push([key, ref(item[key])]);
          }
          records.push([kind, entries, length]);
          break;
        }
        case "Map": {
          const entries = workList();
          for (const [key, val] of Map.prototype.entries.call(item)) entries.push([ref(key), ref(val)]);
          records.push([kind, entries]);
          break;
        }
        case "Set": {
          const entries = workList();
          for (const val of Set.prototype.values.call(item)) entries.push(ref(val));
          records.push([kind, entries]);
          break;
        }
        case "Boolean": case "Number": case "String": case "BigInt":
          records.push(["box", ref(item.valueOf())]); break;
        case "Date": records.push([kind, ref(Date.prototype.getTime.call(item))]); break;
        case "RegExp": records.push([kind, item.source, item.flags]); break;
        case "Error": {
          const message = Object.getOwnPropertyDescriptor(item, "message");
          records.push([kind, item.name, message && "value" in message ? String(message.value) : "",
            Object.hasOwn(item, "cause") ? ref(item.cause) : null,
            Object.hasOwn(item, "cause"), typeof item.stack === "string" ? item.stack : null]);
          break;
        }
        case "DOMRect": case "DOMRectReadOnly": case "DOMQuad":
        case "DOMMatrix": case "DOMMatrixReadOnly":
        case "DOMPoint": case "DOMPointReadOnly":
          records.push([kind,geometry(item).map(ref)]); break;
        case "DOMException": records.push([kind, item.message, item.name]); break;
        case "ArrayBuffer":
          if (item.detached) fail();
          records.push([kind, bytes.push(item) - 1, item.resizable ? item.maxByteLength : null]);
          break;
        case "VideoFrame": case "AudioData": case "EncodedAudioChunk": case "EncodedVideoChunk": {
          if(kind==="VideoFrame")hasFrame=true;
          const [meta,storage] = media("pack",kind,item);
          records.push([kind,meta,bytes.push(storage)-1]);
          break;
        }
        case "ImageData": {
          const pixels = canvas("pixels", item);
          if (!pixels || pixels[0].buffer.detached) fail();
          records.push([kind, ref(pixels[0]), pixels[1], pixels[2], pixels[3], pixels[4]]);
          break;
        }
        case "OffscreenCanvas":
        case "ImageBitmap": {
          if(kind==="OffscreenCanvas" && !graphics.has(item)) fail();
          if(canvas("validate",item)!==kind)fail();
          const [width,height,buffer,space,wide]=canvas("pack",item);
          records.push([kind,width,height,buffer?bytes.push(buffer)-1:null,graphics.get(item)?.[1]??null,space,wide]);
          break;
        }
        case "WebAssembly.Module":
          hasModule = true;
          records.push([kind, bytes.push(wasm(item,false)) - 1]);
          break;
        case "FileList": records.push([kind,files(item).map(ref)]); break;
        case "Blob": case "File":
          records.push([kind, bytes.push(item) - 1, item.type, item.name, item.lastModified]);
          break;
        default:
          if (!ArrayBuffer.isView(item) || (kind !== "DataView" && !Object.hasOwn(typed, kind))) fail();
          records.push(["view", ref(item.buffer), kind, item.byteOffset,
            kind === "DataView" ? item.byteLength : item.length]);
      }
    }
    // Lock sources only after getters, graph serialization and byte
    // attachment validation have all succeeded. A stream's private
    // transport never appears in the public MessageEvent.ports list.
    function commit() {
      for (const [item,kind] of resources) media("validate",kind,item);
      for (const [stream, [name]] of endpoints) if (pipes.kind(stream) !== name) fail();
      for(const [item,[kind]] of graphics) if(canvas('validate',item)!==kind) fail();
      const links = workList(), hidden = workList();
      try {
        for (const stream of streams) {
          if(resources.has(stream)) continue;
          const g=graphics.get(stream);
          if(g && g[1]===null)continue;
          const link = g?canvas("link",stream):pipes.prepare(stream,endpoints.get(stream)[0]);
          links.push(link);
          hidden.push(...link.ports);
        }
        for (const link of links) link.start();
        for (const item of graphics.keys()) canvas("detach",item);
        for (const [item,kind] of resources) media("close",kind,item);
        return hidden;
      } catch (error) {
        for (const link of links) link.discard();
        throw error;
      }
    }
    const bound=hasFrame||Array.from(graphics.values()).some(([kind])=>kind==="OffscreenCanvas");
    return [[root, records], bytes, commit, hasModule, bound];
  }

  function decode(packet, bytes, ports) {
    const [root, records] = packet;
    const objects = workList(records.length);
    function deref(v) {
      if (!Array.isArray(v)) return v;
      switch (v[0]) {
        case "ref": return objects[v[1]];
        case "port": return ports[v[1]];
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
        case "ReadableStream": case "WritableStream": case "TransformStream":
          objects[i] = pipes.receive(kind, ports[a], ports[a+1]); break;
        case "VideoFrame": case "AudioData": case "EncodedAudioChunk": case "EncodedVideoChunk":
          objects[i]=media("receive",kind,a,bytes[b]); break;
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
        case "DOMQuad": {
          const p=a.map(deref);
          objects[i]=new DOMQuad(...[0,4,8,12].map(i=>({x:p[i],y:p[i+1],z:p[i+2],w:p[i+3]})));
          break;
        }
        case "DOMRect": objects[i]=new DOMRect(...a.map(deref)); break;
        case "DOMRectReadOnly": objects[i]=new DOMRectReadOnly(...a.map(deref)); break;
        case "DOMPoint": objects[i]=new DOMPoint(...a.map(deref)); break;
        case "DOMPointReadOnly": objects[i]=new DOMPointReadOnly(...a.map(deref)); break;
        case "DOMMatrix": objects[i]=new DOMMatrix(a.map(deref)); break;
        case "DOMMatrixReadOnly": objects[i]=new DOMMatrixReadOnly(a.map(deref)); break;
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
        case "ImageBitmap": case "OffscreenCanvas":
          objects[i]=canvas("receive",kind,a,b,c===null?null:bytes[c],d===null?null:ports[d],records[i][5],records[i][6]);break;
        case "WebAssembly.Module": objects[i] = wasm(bytes[a],true); break;
        case "Blob": objects[i] = new Blob([bytes[a]], {type:b}); break;
        case "File": objects[i] = new File([bytes[a]], c, {type:b, lastModified:d}); break;
        case "FileList": case "ImageData": case "view": break;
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
    // ImageData owns a typed array that can also appear elsewhere in
    // the graph. Reuse that view after the backing buffers are decoded.
    for (let i = 0; i < records.length; i++) {
      const [kind, view, width, height, colorSpace, pixelFormat] = records[i];
      if (kind === "FileList") objects[i]=files(view.map(deref));
      if (kind === "ImageData") objects[i] = canvas("image", deref(view), width, height, {colorSpace,pixelFormat});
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
