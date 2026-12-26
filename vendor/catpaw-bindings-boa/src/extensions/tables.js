(proto, name) => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable: true, get, set });
  };
  const named = (list) => {
    list.item = (i) => list[i] ?? null;
    list.namedItem = (key) => list.find((e) => e.id === key || e.name === key) ?? null;
    return list;
  };
  const children = (e, elements) =>
    named(Array.from(e.children).filter((c) => elements.includes(c.localName)));
  if (name === "HTMLTableRowElement")
    define(proto, "cells", function () {
      return children(this, ["th", "td"]);
    });
  if (name === "HTMLTableSectionElement")
    define(proto, "rows", function () {
      return children(this, ["tr"]);
    });
  if (name === "HTMLTableElement")
    define(proto, "rows", function () {
      return named(
        Array.from(this.querySelectorAll("tr")).filter((tr) => tr.closest("table") === this),
      );
    });
  if (name === "HTMLTableElement")
    define(proto, "tBodies", function () {
      return children(this, ["tbody"]);
    });
  if (name === "HTMLTableRowElement")
    define(proto, "rowIndex", function () {
      return this.closest("table")?.rows.indexOf(this) ?? -1;
    });
  if (name === "HTMLTableCellElement")
    define(proto, "cellIndex", function () {
      return this.parentElement?.cells?.indexOf(this) ?? -1;
    });
};
