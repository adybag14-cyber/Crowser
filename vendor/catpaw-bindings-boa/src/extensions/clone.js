(DOMException, objectToString, errorConstructors, port, pipes, wasm, canvas, files, geometry, transferable, media) => {
  "use strict";
  // The structured clone algorithm for values that stay in this realm.
  const transfer = ArrayBuffer.prototype.transfer;
  const detached = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, "detached").get;
  const view = ArrayBuffer.isView;
  const typedArrays = {
    Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array,
    Int32Array, Uint32Array, BigInt64Array, BigUint64Array, Float32Array, Float64Array
  };
  if (typeof Float16Array === "function") typedArrays.Float16Array = Float16Array;
  function structuredClone(value, options, collectPorts = false, storage = false) {
    const ports = [];
    const seen = new Map(), commit = [];
    const tagOf = value => objectToString.call(value).slice(8, -1);
    const copyProperties = (input, output) => {
      for (const key of Object.keys(input)) {
        if (Object.hasOwn(input, key)) Object.defineProperty(output, key, {
          value: clone(input[key]), writable: true, enumerable: true, configurable: true
        });
      }
      return output;
    };
    const fail = (what) => {
      throw new DOMException(`${what} could not be cloned.`, "DataCloneError");
    };
    // Validate the transfer list before detaching anything. The clone graph
    // has one destination per object, even when a buffer also has views.
    if (options != null && Object(options) !== options)
      throw new TypeError("Invalid structured clone options");
    const list = options == null ? undefined : options.transfer;
    if (list !== undefined && (list == null || typeof list[Symbol.iterator] !== "function"))
      throw new TypeError("A transfer list must be a sequence");
    const transfers = list === undefined ? [] : [...list];
    const unique = new Set();
    function validate(item) {
      if (Object(item) !== item) throw new TypeError("A transferable must be an object");
      switch (tagOf(item)) {
        case "AudioData": case "VideoFrame":
          media("validate",tagOf(item),item);
          break;
        case "OffscreenCanvas":
        case "ImageBitmap":
          if (canvas("validate",item)!==tagOf(item)) fail("Invalid canvas");
          break;
        case "MessagePort":
          if (!port(item)) fail("A detached MessagePort");
          break;
        case "ArrayBuffer":
          if (detached.call(item)) fail("A detached ArrayBuffer");
          if (!transferable(item)) fail("A non-transferable ArrayBuffer");
          break;
        case "ReadableStream":
        case "WritableStream":
        case "TransformStream":
          pipes.kind(item);
          break;
        default: fail("An unsupported transferable");
      }
    }
    for (const item of transfers) {
      if (unique.has(item)) fail("A duplicate transferable");
      unique.add(item);
      validate(item);
    }
    for (const item of transfers) {
      if (tagOf(item) === "TransformStream" &&
          (unique.has(item.readable) || unique.has(item.writable)))
        fail("A transform and its endpoints");
    }
    const links = [];
    for (const item of transfers) {
      switch (tagOf(item)) {
        case "AudioData": case "VideoFrame": {
          const kind=tagOf(item);
          seen.set(item,media("clone",kind,item));
          commit.push(()=>media("close",kind,item));
          break;
        }
        case "OffscreenCanvas":
        case "ImageBitmap":
          seen.set(item,canvas("move",item));
          commit.push(()=>canvas("detach",item));
          break;
        case "MessagePort": {
          const dest = port(item, null);
          ports.push(dest);
          seen.set(item, dest);
          commit.push(() => port(item, dest));
          break;
        }
        case "ArrayBuffer":
          commit.push(() => transfer.call(item, 0));
          break;
        case "ReadableStream":
        case "WritableStream":
        case "TransformStream": {
          const name = pipes.kind(item);
          const link = pipes.prepare(item, name);
          links.push(link);
          seen.set(item, pipes.receive(name, ...link.ports));
          commit.push(link.start);
          break;
        }
      }
    }
    const clone = (input) => {
      const type = typeof input;
      if (type === "function") fail("A function");
      if (type === "symbol") fail("A symbol");
      if (input === null || type !== "object") return input;
      if (seen.has(input)) return seen.get(input);

      const tag = tagOf(input);
      const remember = (output) => {
        seen.set(input, output);
        return output;
      };
      switch (tag) {
        case "Boolean":
        case "Number":
        case "String":
        case "BigInt":
          return remember(Object(input.valueOf()));
        case "Date":
          return remember(new Date(input.getTime()));
        case "RegExp":
          return remember(new RegExp(input.source, input.flags));
        case "VideoFrame": case "AudioData": case "EncodedAudioChunk": case "EncodedVideoChunk":
          if(storage) fail(tag);
          return remember(media("clone",tag,input));
        case "ImageData": {
          const pixels = canvas("pixels", input);
          if (!pixels || detached.call(pixels[0].buffer)) fail("Invalid ImageData");
          return remember(canvas("image", clone(pixels[0]), pixels[1], pixels[2], {colorSpace:pixels[3],pixelFormat:pixels[4]}));
        }
        case "ImageBitmap":
          return remember(canvas("clone",input));
        case "DOMRect": return remember(new DOMRect(...geometry(input)));
        case "DOMRectReadOnly": return remember(new DOMRectReadOnly(...geometry(input)));
        case "DOMMatrix": return remember(new DOMMatrix(geometry(input)));
        case "DOMMatrixReadOnly": return remember(new DOMMatrixReadOnly(geometry(input)));
        case "DOMPoint": return remember(new DOMPoint(...geometry(input)));
        case "DOMPointReadOnly": return remember(new DOMPointReadOnly(...geometry(input)));
        case "DOMQuad": {
          const p=geometry(input);
          return remember(new DOMQuad(...[0,4,8,12].map(i=>({x:p[i],y:p[i+1],z:p[i+2],w:p[i+3]}))));
        }
        case "DOMException":
          return remember(new DOMException(input.message, input.name));
        case "FileList":
          return remember(files(files(input).map(clone)));
        case "File":
          return remember(new File([input], input.name, {type: input.type, lastModified: input.lastModified}));
        case "WebAssembly.Module":
          return remember(wasm(wasm(input,false),true));
        case "Blob":
          return remember(input.slice(0, input.size, input.type));
        case "ArrayBuffer": {
          if (detached.call(input)) fail("A detached ArrayBuffer");
          const dest = new ArrayBuffer(input.byteLength, input.resizable ?
            {maxByteLength: input.maxByteLength} : undefined);
          new Uint8Array(dest).set(new Uint8Array(input));
          return remember(dest);
        }
        case "Map": {
          const output = remember(new Map());
          for (const [key, item] of input) output.set(clone(key), clone(item));
          return output;
        }
        case "Set": {
          const output = remember(new Set());
          for (const item of input) output.add(clone(item));
          return output;
        }
        case "Array": {
          const output = remember(new Array(input.length));
          return copyProperties(input, output);
        }
        case "Error": {
          const name = input.name;
          const constructor = Object.hasOwn(errorConstructors, name) ? errorConstructors[name] : Error;
          const message = Object.getOwnPropertyDescriptor(input, "message");
          const output = remember(message && "value" in message
            ? new constructor(String(message.value)) : new constructor());
          if (Object.hasOwn(input, "cause")) Object.defineProperty(output, "cause", {
            value: clone(input.cause), configurable: true, writable: true
          });
          if (typeof input.stack === "string") {
            Object.defineProperty(output, "stack", {
              value: input.stack,
              writable: true,
              configurable: true,
            });
          }
          return output;
        }
        case "Object": {
          const output = remember({});
          return copyProperties(input, output);
        }
        default:
          if (view(input)) {
            const buffer = clone(input.buffer);
            return remember(
              tag === "DataView"
                ? new DataView(buffer, input.byteOffset, input.byteLength)
                : new typedArrays[tag](buffer, input.byteOffset, input.length),
            );
          }
          return fail(`A ${tag} object`);
      }
    };
    let result;
    try {
      result = clone(value);
      for (const item of transfers) validate(item);
      for (const action of commit) action();
    } catch (error) {
      for (const link of links) link.discard();
      throw error;
    }
    return collectPorts ? [result, ports] : result;
  }

  return structuredClone;
};
