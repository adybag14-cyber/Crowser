// Keep codec state on one TransformStream, including incomplete input
// spanning chunk boundaries and the BOM flags of the decoder.
(() => {
  "use strict";
  const state = new WeakMap();
  function record(self) {
    const value = state.get(self);
    if (!value) throw new TypeError("Illegal invocation");
    return value;
  }
  class TextDecoderStream {
    constructor(label="utf-8", options={}) {
      const codec = new TextDecoder(label,options);
      const stream = new TransformStream({
        transform(chunk, controller) {
          if (!(chunk instanceof ArrayBuffer || ArrayBuffer.isView(chunk) ||
                (typeof SharedArrayBuffer !== "undefined" && chunk instanceof SharedArrayBuffer)))
            throw new TypeError("Decoder input must be a buffer or a view");
          const value = codec.decode(chunk,{stream:true});
          if(value.length) controller.enqueue(value);
        },
        flush(controller) {
          const value = codec.decode();
          if(value.length) controller.enqueue(value);
        }
      });
      state.set(this, {codec, stream});
    }
    get encoding() { return record(this).codec.encoding; }
    get fatal() { return record(this).codec.fatal; }
    get ignoreBOM() { return record(this).codec.ignoreBOM; }
    get readable() { return record(this).stream.readable; }
    get writable() { return record(this).stream.writable; }
    get [Symbol.toStringTag]() { return "TextDecoderStream"; }
  }
  class TextEncoderStream {
    constructor() {
      const codec = new TextEncoder();
      let pending="";
      const stream = new TransformStream({
        transform(chunk, controller) {
          if(typeof chunk==="symbol")throw new TypeError("Cannot encode a symbol");
          let value = pending + String(chunk);
          pending="";
          const tail = value.charCodeAt(value.length-1);
          if(tail >= 0xd800 && tail <= 0xdbff){
            pending=value.slice(-1);
            value=value.slice(0,-1);
          }
          if(value.length)controller.enqueue(codec.encode(value));
        },
        flush(controller) {
          if(pending)controller.enqueue(codec.encode(pending));
        }
      });
      state.set(this, {codec, stream});
    }
    get encoding() { return record(this).codec.encoding; }
    get readable() { return record(this).stream.readable; }
    get writable() { return record(this).stream.writable; }
    get [Symbol.toStringTag]() { return "TextEncoderStream"; }
  }
  for (const Ctor of [TextEncoderStream,TextDecoderStream]) {
    for (const name of Object.getOwnPropertyNames(Ctor.prototype)) {
      if (name !== "constructor") Object.defineProperty(Ctor.prototype,name,{enumerable:true});
    }
    Object.defineProperty(Ctor.prototype, Symbol.toStringTag, {value:Ctor.name, configurable:true});
  }
  return {TextEncoderStream,TextDecoderStream};
})()
