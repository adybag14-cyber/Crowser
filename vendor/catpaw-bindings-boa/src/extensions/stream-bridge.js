(NativeReadable, api) => {
  "use strict";
  // Fetch and Blob still use the Rust transport. Keep the public stream
  // stable, and read the backing stream only when the consumer requests it.
  const exposed = new WeakMap();
  const backing = new WeakMap();
  const { ReadableStream, readForFetch } = api;
  const NativePromise = Promise;
  // Internal Fetch reads must not treat an inherited "then" on a public
  // iteration result as a substitute for the actual stream chunk.
  function bodyRead(reader) {
    return new NativePromise((resolve, reject) => readForFetch(reader, {
      __proto__: null,
      _chunkSteps(value) { resolve({ __proto__: null, value, done: false }); },
      _closeSteps() { resolve({ __proto__: null, done: true }); },
      _errorSteps: reject
    }));
  }
  // The ponyfill uses a fallback async iterator prototype when dynamic
  // compilation is unavailable. Chain it to this realm's actual intrinsic.
  const iterator = Object.getPrototypeOf(new ReadableStream().values());
  const asyncIterator = Object.getPrototypeOf(Object.getPrototypeOf(async function* () {}).prototype);
  Object.setPrototypeOf(iterator, asyncIterator);
  const locked = Object.getOwnPropertyDescriptor(ReadableStream.prototype, "locked").get;
  function remember(native, stream) {
    exposed.set(native, stream);
    backing.set(stream, native);
    return native;
  }
  function acquire(stream) {
    const reader = stream.getReader();
    reader.closed.catch(() => {});
    return reader;
  }
  function wrap(native, used) {
    const existing = exposed.get(native);
    if (existing) return existing;
    let reader;
    const stream = new ReadableStream({
      type: "bytes",
      async pull(controller) {
        if (!reader) reader = acquire(native);
        const chunk = await reader.read();
        if (chunk.done) {
          controller.close();
          if (controller.byobRequest) controller.byobRequest.respond(0);
        } else if (chunk.value.byteLength) {
          // Byte stream enqueue transfers the buffer. Never detach a chunk
          // still belonging to another Rust tee branch.
          controller.enqueue(new Uint8Array(chunk.value));
        }
      },
      cancel(reason) {
        return (reader || native).cancel(reason);
      }
    });
    remember(native, stream);
    if (used) acquire(stream).read().catch(() => {});
    return stream;
  }
  function toNative(stream, reserve) {
    if (locked.call(stream) || stream._disturbed)
      throw new TypeError("The body stream is locked or disturbed");
    let reader = reserve ? acquire(stream) : null;
    const native = new NativeReadable({
      async pull(controller) {
        if (!reader) reader = acquire(stream);
        // Fetch byte consumption concatenates chunks. Empty views cannot
        // change the result, so keep the pending read on the JS side until
        // data or EOF arrives. The public stream still exposes empty chunks.
        for (;;) {
          const result = await bodyRead(reader);
          if (result.done) return controller.close();
          if (!(result.value instanceof Uint8Array)) throw new TypeError("Body chunks must be Uint8Array values");
          if (result.value.byteLength) return controller.enqueue(result.value);
        }
      },
      cancel(reason) {
        return (reader || stream).cancel(reason);
      }
    }, { highWaterMark: 0 });
    return remember(native, stream);
  }
  function fromJS(value) {
    try { locked.call(value); } catch (_) { return; }
    return toNative(value, false);
  }
  function reserve(native) {
    const stream = exposed.get(native);
    if (stream) return toNative(stream, true);
  }
  function tee(native) {
    const stream = exposed.get(native);
    if (!stream) return;
    check(native);
    const branches = ReadableStream.prototype.tee.call(stream);
    // Byte streams already transfer separate buffers for the two readers.
    // For a default stream, Fetch clones each chunk for the second branch.
    const second = branches[1]._readableStreamController instanceof api.ReadableByteStreamController
      ? branches[1]
      : branches[1].pipeThrough(new api.TransformStream({
          transform(value, controller) { controller.enqueue(structuredClone(value)); }
        }));
    return [toNative(branches[0], false), toNative(second, false)];
  }
  function check(native) {
    const stream = exposed.get(native);
    if (stream && (locked.call(stream) || stream._disturbed))
      throw new TypeError("Request body is locked or disturbed");
  }
  function move(native) {
    const stream = exposed.get(native);
    if (!stream) return;
    const target = toNative(stream, true);
    exposed.delete(target);
    backing.set(stream, native);
    return target;
  }
  function disturbed(native) {
    const stream = exposed.get(native);
    return !!(stream && stream._disturbed);
  }
  function textStream(native) {
    // A null body stays unused. Each read returns a new, closed stream.
    if (native == null) return new ReadableStream({ start(c) { c.close(); } });
    check(native);
    const source = wrap(native, false);
    return ReadableStream.prototype.pipeThrough.call(source, new TextDecoderStream());
  }
  return { ...api, wrap, fromJS, reserve, check, move, tee, disturbed, textStream };
}
