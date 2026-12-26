(() => {
  // NodeFilter is a callback interface: script passes its own functions or
  // objects for it. What exists under the name is the holder of its
  // constants, which is not a constructor.
  const NodeFilter = () => {
    throw new TypeError("Illegal constructor");
  };
  const filterConstants = {
    FILTER_ACCEPT: 1,
    FILTER_REJECT: 2,
    FILTER_SKIP: 3,
    SHOW_ALL: 0xffffffff,
    SHOW_ELEMENT: 0x1,
    SHOW_ATTRIBUTE: 0x2,
    SHOW_TEXT: 0x4,
    SHOW_CDATA_SECTION: 0x8,
    SHOW_ENTITY_REFERENCE: 0x10,
    SHOW_ENTITY: 0x20,
    SHOW_PROCESSING_INSTRUCTION: 0x40,
    SHOW_COMMENT: 0x80,
    SHOW_DOCUMENT: 0x100,
    SHOW_DOCUMENT_TYPE: 0x200,
    SHOW_DOCUMENT_FRAGMENT: 0x400,
    SHOW_NOTATION: 0x800,
  };
  for (const key of Object.keys(filterConstants)) {
    Object.defineProperty(NodeFilter, key, {
      value: filterConstants[key],
      enumerable: true,
    });
  }
  Object.defineProperty(NodeFilter, "name", { value: "NodeFilter", configurable: true });
  return NodeFilter;
})();
