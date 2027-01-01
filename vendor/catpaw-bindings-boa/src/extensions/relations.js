// Element-valued reflections store explicit references independently of
// their content attribute. An attribute write (even another "") clears
// those references before the next read.
(() => {
  "use strict";
  const records = new WeakMap();
  function record(element, attr) {
    let attributes = records.get(element);
    if (!attributes) records.set(element, attributes = new Map());
    let state = attributes.get(attr);
    if (!state) attributes.set(attr, state = {});
    if (state.observer?.takeRecords().length) {
      state.observer.disconnect();
      state.observer = state.explicit = undefined;
    }
    return state;
  }
  function byId(root, id) {
    if (!id) return null;
    if (root.getElementById) return root.getElementById(id);
    if (root.id === id) return root;
    return Array.from(root.querySelectorAll("[id]")).find(el => el.id === id) ?? null;
  }
  function inScope(element, target) {
    const scope = target.getRootNode();
    for (let root = element.getRootNode(); root; root = root.host?.getRootNode()) {
      if (scope === root) return true;
    }
    return false;
  }
  function check(value) {
    if (!(value instanceof Element)) throw new TypeError("Expected an Element");
    return value;
  }
  return function(element, attr, multiple, ...args) {
    const state = record(element, attr);
    if (args.length) {
      const value = args[0];
      if (value == null) {
        state.observer?.disconnect();
        state.observer = state.explicit = undefined;
        element.removeAttribute(attr);
        return;
      }
      if (multiple && typeof value[Symbol.iterator] !== "function")
        throw new TypeError("Expected a sequence of elements");
      const items = multiple ? Array.from(value, check) : [check(value)];
      element.setAttribute(attr, "");
      state.explicit = items;
      state.observer?.disconnect();
      state.observer = new MutationObserver(entries => {
        if (entries.length) state.explicit = undefined;
      });
      state.observer.observe(element, {attributeFilter: [attr]});
      return;
    }
    const value = element.getAttribute(attr);
    if (value === null) {
      state.last = null;
      return null;
    }
    let items;
    if (state.explicit && value === "") {
      items = state.explicit.filter(target => inScope(element, target));
    } else {
      const root = element.getRootNode();
      const ids = multiple ? value.split(/[\t\n\f\r ]+/) : [value];
      items = ids.map(id => byId(root, id)).filter(Boolean);
    }
    if (!multiple) return items[0] ?? null;
    if (state.last?.length === items.length && items.every((v,i) => v === state.last[i]))
      return state.last;
    return state.last = Object.freeze(items);
  };
})
