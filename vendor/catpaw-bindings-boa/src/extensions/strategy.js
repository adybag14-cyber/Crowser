(name) => {
  // The queuing strategies are plain script: their `size` is a function.
  const countSize = () => 1;
  Object.defineProperty(countSize, "name", { value: "size" });
  const byteLengthSize = (chunk) => chunk.byteLength;
  Object.defineProperty(byteLengthSize, "name", { value: "size" });
  function strategyClass(name, size) {
    const marks = new WeakMap();
    class Strategy {
      constructor(init) {
        if (typeof init !== "object" || init === null) {
          throw new TypeError(`Failed to construct '${name}': 1 argument required.`);
        }
        if (!("highWaterMark" in init)) {
          throw new TypeError(
            `Failed to construct '${name}': required member highWaterMark is undefined.`,
          );
        }
        marks.set(this, Number(init.highWaterMark));
      }
      get highWaterMark() {
        if (!marks.has(this)) throw new TypeError("Illegal invocation");
        return marks.get(this);
      }
      get size() {
        if (!marks.has(this)) throw new TypeError("Illegal invocation");
        return size;
      }
    }
    Object.defineProperty(Strategy, "name", { value: name });
    Object.defineProperty(Strategy.prototype, Symbol.toStringTag, {
      value: name,
      configurable: true,
    });
    return Strategy;
  }
  return strategyClass(name, name === "CountQueuingStrategy" ? countSize : byteLengthSize);
};
