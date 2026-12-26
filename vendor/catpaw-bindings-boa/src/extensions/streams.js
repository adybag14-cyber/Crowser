(streamPrototype) => {
  const values = function values(options) {
    const reader = this.getReader();
    const preventCancel = options != null && Boolean(options.preventCancel);
    let finished = false;
    return {
      next() {
        if (finished) return Promise.resolve({ value: undefined, done: true });
        return reader.read().then(
          (result) => {
            if (result.done) {
              finished = true;
              reader.releaseLock();
            }
            return result;
          },
          (error) => {
            finished = true;
            reader.releaseLock();
            throw error;
          },
        );
      },
      return(value) {
        finished = true;
        const cancelled = preventCancel ? Promise.resolve() : reader.cancel(value);
        return cancelled.then(() => {
          reader.releaseLock();
          return { value, done: true };
        });
      },
      [Symbol.asyncIterator]() {
        return this;
      },
    };
  };
  Object.defineProperty(streamPrototype, "values", {
    value: values,
    writable: true,
    configurable: true,
  });
  Object.defineProperty(streamPrototype, Symbol.asyncIterator, {
    value: values,
    writable: true,
    configurable: true,
  });
};
