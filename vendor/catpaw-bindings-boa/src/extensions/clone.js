(DOMException, objectToString, errorConstructors) => {
  "use strict";
  // The structured clone algorithm for values that stay in this realm.
  function structuredClone(value) {
    const seen = new Map();
    const fail = (what) => {
      throw new DOMException(`${what} could not be cloned.`, "DataCloneError");
    };
    const clone = (input) => {
      const type = typeof input;
      if (type === "function") fail("A function");
      if (type === "symbol") fail("A symbol");
      if (input === null || type !== "object") return input;
      if (seen.has(input)) return seen.get(input);

      const tag = objectToString.call(input).slice(8, -1);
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
        case "ArrayBuffer":
          return remember(input.slice(0));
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
          for (const key of Object.keys(input)) output[key] = clone(input[key]);
          return output;
        }
        case "Error": {
          const constructor = errorConstructors[input.name] || Error;
          const output = remember(new constructor(input.message));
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
          for (const key of Object.keys(input)) output[key] = clone(input[key]);
          return output;
        }
        default:
          if (ArrayBuffer.isView(input)) {
            const buffer = clone(input.buffer);
            return remember(
              tag === "DataView"
                ? new DataView(buffer, input.byteOffset, input.byteLength)
                : new input.constructor(buffer, input.byteOffset, input.length),
            );
          }
          return fail(`A ${tag} object`);
      }
    };
    return clone(value);
  }

  return structuredClone;
};
