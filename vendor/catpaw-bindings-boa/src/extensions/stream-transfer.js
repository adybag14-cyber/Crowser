(() => {
  "use strict";
  // Each direction uses a private port pair. A pull grants a single write.
  // Messages carry structured data, including error and cancellation reasons.
  function finish(port, kind, reason) {
    try { port.postMessage([kind, reason]); }
    catch (error) {
      try { port.postMessage(["error", error]); } catch {}
      throw error;
    } finally { port.close(); }
  }
  function readable(port) {
    let pending;
    return new ReadableStream({
      start(controller) {
        port.onmessage = ({data:[kind, value]}) => {
          if (kind === "chunk") controller.enqueue(value);
          else {
            if (kind === "close") controller.close();
            else controller.error(value);
            port.close();
          }
          const done = pending;
          pending = null;
          done?.();
        };
        port.onmessageerror = () => {
          const reason = new DOMException("Could not deserialize a chunk", "DataCloneError");
          controller.error(reason);
          pending?.();
          finish(port, "error", reason);
        };
      },
      pull() {
        return new Promise(resolve => {
          pending = resolve;
          port.postMessage(["pull"]);
        });
      },
      cancel(reason) {
        pending?.();
        finish(port, "error", reason);
      }
    }, {highWaterMark:0});
  }

  function writable(port) {
    let resume, error, failed = false;
    const wait = () => new Promise(resolve => { resume = resolve; });
    let demand = wait();
    return new WritableStream({
      start(controller) {
        port.onmessage = ({data:[kind, value]}) => {
          if (kind === "error") {
            failed = true;
            error = value;
            controller.error(value);
            port.close();
          }
          resume();
        };
      },
      async write(value) {
        await demand;
        if (failed) throw error;
        demand = wait();
        try { port.postMessage(["chunk", value]); }
        catch (reason) {
          finish(port, "error", reason);
          throw reason;
        }
      },
      close() { finish(port, "close"); },
      abort(reason) { finish(port, "error", reason); }
    });
  }

  function kind(stream) {
    // Use internal stream slots to check the brand, including locked pairs.
    const name = Object.prototype.toString.call(stream).slice(8, -1);
    const fail = () => { throw new DOMException("Invalid or locked stream", "DataCloneError"); };
    try {
      const locked = (ctor, s) => Object.getOwnPropertyDescriptor(ctor.prototype, "locked").get.call(s);
      if (name === "ReadableStream" && !locked(ReadableStream, stream)) return name;
      if (name === "WritableStream" && !locked(WritableStream, stream)) return name;
      if (name === "TransformStream") {
        const side = key => Object.getOwnPropertyDescriptor(TransformStream.prototype, key).get.call(stream);
        if (!locked(ReadableStream, side("readable")) && !locked(WritableStream, side("writable"))) return name;
      }
    } catch { fail(); }
    fail();
  }
  function connect(stream, name, first, second) {
    const pipe = (from, to) => ReadableStream.prototype.pipeTo.call(from, to).catch(() => {});
    if (name === "ReadableStream") pipe(stream, writable(first));
    else if (name === "WritableStream") pipe(readable(first), stream);
    else {
      pipe(stream.readable, writable(first));
      pipe(readable(second), stream.writable);
    }
  }
  function receive(name, first, second) {
    if (name === "ReadableStream") return readable(first);
    if (name === "WritableStream") return writable(first);
    // The bundled Streams implementation stores its two endpoints here.
    const pair = new TransformStream();
    pair._readable = readable(first);
    pair._writable = writable(second);
    return pair;
  }
  function prepare(stream, name) {
    const first = new MessageChannel();
    const second = name === "TransformStream" ? new MessageChannel() : null;
    return {
      ports: second ? [first.port2, second.port2] : [first.port2],
      start() { connect(stream, name, first.port1, second?.port1); },
      discard() {
        first.port1.close(); first.port2.close();
        second?.port1.close(); second?.port2.close();
      },
    };
  }
  return {kind, prepare, receive};
})()
