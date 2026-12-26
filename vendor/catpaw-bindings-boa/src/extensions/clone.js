(DOMException, objectToString, errorConstructors, port) => {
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
  function structuredClone(value, options, collectPorts = false) {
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
        case "MessagePort":
          if (!port(item)) fail("A detached MessagePort");
          break;
        case "ArrayBuffer":
          if (detached.call(item)) fail("A detached ArrayBuffer");
          break;
        case "ReadableStream":
        case "WritableStream":
          if (item.locked) fail("A locked stream");
          break;
        case "TransformStream":
          if (item.readable.locked || item.writable.locked) fail("A locked stream");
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
    // Forward data and errors through independent queues. The sender is
    // locked only once the full graph has been cloned successfully.
    function readable(source) {
      let reader, reading = false, ended = false;
      return new ReadableStream({
        start(controller) {
          commit.push(() => {
            reader = source.getReader();
            reader.closed.then(() => {
              if (!ended && !reading) { ended = true; controller.close(); }
            }, reason => {
              if (!ended) { ended = true; controller.error(copyReason(reason)); }
            }).catch(() => {});
          });
        },
        async pull(controller) {
          try {
            reading = true;
            const {value, done} = await reader.read();
            reading = false;
            if (ended) return;
            if (done) { ended = true; controller.close(); }
            else controller.enqueue(structuredClone(value));
          } catch (e) {
            if (!ended) {
              ended = true;
              controller.error(copyReason(e));
              reader.cancel(copyReason(e)).catch(() => {});
            }
          }
        },
        cancel(reason) { ended = true; return reader.cancel(copyReason(reason)); }
      }, {highWaterMark: 0});
    }
    function writable(destination) {
      let writer;
      return new WritableStream({
        start(controller) {
          commit.push(() => {
            writer = destination.getWriter();
            writer.closed.catch(reason => controller.error(copyReason(reason)));
          });
        },
        async write(value) {
          try { await writer.write(structuredClone(value)); }
          catch (e) { throw copyReason(e); }
        },
        close() { return writer.close(); },
        abort(reason) { return writer.abort(copyReason(reason)); }
      });
    }
    function copyReason(reason) {
      try { return structuredClone(reason); }
      catch (error) { return error; }
    }
    for (const item of transfers) {
      switch (tagOf(item)) {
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
        case "ReadableStream": seen.set(item, readable(item)); break;
        case "WritableStream": seen.set(item, writable(item)); break;
        case "TransformStream": {
          // Reconstitute the pair using the same internal slots as the
          // realm's stream implementation. The two directions are independent.
          const destination = new TransformStream();
          destination._readable = readable(item.readable);
          destination._writable = writable(item.writable);
          seen.set(item, destination);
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
        case "DOMException":
          return remember(new DOMException(input.message, input.name));
        case "File":
          return remember(new File([input], input.name, {type: input.type, lastModified: input.lastModified}));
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
          const output = remember(new constructor(input.message));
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
    const result = clone(value);
    for (const item of transfers) validate(item);
    for (const action of commit) action();
    return collectPorts ? [result, ports] : result;
  }

  return structuredClone;
};
