((start, step) => {
  "use strict";
  const Transform = TransformStream;
  function make(decode, name) {
    const states = new WeakMap();
    function stream(receiver) {
      const value = states.get(receiver);
      if (!value) throw new TypeError("Illegal invocation");
      return value;
    }
    const Ctor = class {
      constructor(format) {
        if (!arguments.length || typeof format === "symbol") throw new TypeError("Expected a compression format");
        const context = start(String(format),decode);
        function write(controller, done, chunk) {
          const result = step(context,done,chunk);
          // The decoder can return a complete prefix followed by an error.
          // Satisfy an outstanding read before signaling the stream error.
          if (result[0] !== undefined) controller.enqueue(result[0]);
          if (!result[1]) throw new TypeError(decode ? "Invalid compressed data" : "Compression failed");
        }
        states.set(this,new Transform({
          transform(chunk, controller) { write(controller,false,chunk); },
          flush(controller) { write(controller,true); }
        }));
      }
      get readable() { return stream(this).readable; }
      get writable() { return stream(this).writable; }
    };
    Object.defineProperty(Ctor,"name",{value:name,configurable:true});
    for (const key of ["readable","writable"]) {
      Object.defineProperty(Ctor.prototype,key,{enumerable:true});
    }
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:name,configurable:true});
    return Ctor;
  }
  return {
    CompressionStream:make(false,"CompressionStream"),
    DecompressionStream:make(true,"DecompressionStream")
  };
})
