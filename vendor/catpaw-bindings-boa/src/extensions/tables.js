(proto, name, collection) => {
  const html = "http://www.w3.org/1999/xhtml";
  const is = (n, tag) => n?.namespaceURI === html && n.localName === tag;
  const section = (n) => is(n, "tbody") || is(n, "thead") || is(n, "tfoot");
  const create = (n, tag) => n.ownerDocument.createElementNS(html, tag);
  const indexOf = (list, node) => Array.prototype.indexOf.call(list, node);
  const define = (key, descriptor) => {
    if (key in proto) return;
    if (descriptor.get) Object.defineProperty(descriptor.get,"name",{value:"get "+key});
    if (descriptor.set) Object.defineProperty(descriptor.set,"name",{value:"set "+key});
    Object.defineProperty(proto, key, {
      enumerable: true, configurable: true, ...descriptor,
    });
  };
  const method = (key, value) => define(key, { value, writable: true });
  const live = (key) => {
    const lists = new WeakMap();
    define(key, { get() {
      if (!lists.has(this)) lists.set(this, collection(this, key === "tBodies"));
      return lists.get(this);
    } });
  };
  const bounds = (i, last) => {
    if (i < -1 || i > last) throw new DOMException("Index outside table collection", "IndexSizeError");
  };
  const remove = (list, value) => {
    const i = value | 0;
    bounds(i, list.length - 1);
    list.item(i === -1 ? list.length - 1 : i)?.remove();
  };
  const table = name === "HTMLTableElement";
  if (table || name === "HTMLTableSectionElement") {
    live("rows");
    method("insertRow", function insertRow(index = -1) {
      const i = index | 0, rows = this.rows, len = rows.length;
      bounds(i, len);
      const row = create(this, "tr");
      if (!len) {
        let parent = this;
        if (table) {
          const bodies = this.tBodies;
          parent = bodies.length ? bodies[bodies.length - 1] : this.createTBody();
        }
        return parent.appendChild(row);
      }
      if (i === -1 || i === len) return rows[len - 1].parentNode.appendChild(row);
      const ref = rows[i];
      return ref.parentNode.insertBefore(row, ref);
    });
    method("deleteRow", function deleteRow(index) {
      if (!arguments.length) throw new TypeError("A row index is required");
      remove(this.rows, index);
    });
  }
  if (table) {
    live("tBodies");
    method("createTBody", function createTBody() {
      const bodies = this.tBodies;
      const after = bodies.length ? bodies[bodies.length - 1].nextSibling : null;
      return this.insertBefore(create(this, "tbody"), after);
    });
    for (const [property, tag, suffix] of [
      ["caption", "caption", "Caption"], ["tHead", "thead", "THead"], ["tFoot", "tfoot", "TFoot"],
    ]) {
      const find = (table) => Array.from(table.children).find((n) => is(n, tag)) ?? null;
      const insert = (table, child) => {
        if (tag === "caption") return table.insertBefore(child, table.firstChild);
        if (tag === "thead") {
          const ref = Array.from(table.children).find((n) => !is(n, "caption") && !is(n, "colgroup"));
          return table.insertBefore(child, ref ?? null);
        }
        return table.appendChild(child);
      };
      define(property, {
        get() { return find(this); },
        set(child) {
          if (child != null) {
            if (tag === "caption" ? !is(child, tag) : !section(child)) {
              throw new TypeError("Expected the appropriate table element");
            }
            if (!is(child, tag)) throw new DOMException("Wrong table section", "HierarchyRequestError");
          }
          find(this)?.remove();
          if (child != null) insert(this, child);
        },
      });
      method("create" + suffix, function () {
        return find(this) ?? insert(this, create(this, tag));
      });
      method("delete" + suffix, function () { find(this)?.remove(); });
    }
  }
  if (name === "HTMLTableRowElement") {
    live("cells");
    define("rowIndex", { get() {
      let owner = this.parentElement;
      if (section(owner)) owner = owner.parentElement;
      return is(owner, "table") ? indexOf(owner.rows, this) : -1;
    } });
    define("sectionRowIndex", { get() {
      const owner = this.parentElement;
      return section(owner) || is(owner, "table") ? indexOf(owner.rows, this) : -1;
    } });
    method("insertCell", function insertCell(index = -1) {
      const i = index | 0, cells = this.cells;
      bounds(i, cells.length);
      return this.insertBefore(create(this, "td"), i === -1 ? null : cells.item(i));
    });
    method("deleteCell", function deleteCell(index) {
      if (!arguments.length) throw new TypeError("A cell index is required");
      remove(this.cells, index);
    });
  }
  if (name === "HTMLTableCellElement") {
    define("cellIndex", { get() {
      const row = this.parentElement;
      return is(row, "tr") ? indexOf(row.cells, this) : -1;
    } });
  }
};
