(host) => {
  "use strict";
  const secret = Symbol(), byRoot = new WeakMap(), data = new WeakMap(), sets = new WeakMap();
  const later = globalThis.setTimeout.bind(globalThis);
  const cancel = globalThis.clearTimeout.bind(globalThis);
  const state = transition => {
    const s = data.get(transition);
    if (!s) throw new TypeError("Illegal invocation");
    return s;
  };
  function typeState(types) {
    const s = sets.get(types);
    if (!s) throw new TypeError("Illegal invocation");
    return s;
  }
  function publish(types) {
    const s = typeState(types);
    if (!s.done && s.root) host("types", s.root, Array.from(s.typeValues));
  }
  function typeName(value) {
    if (typeof value === "symbol") throw new TypeError("Invalid type");
    return String(value);
  }
  // Web IDL setlike objects have their own prototype and a private set.
  // Never expose the backing set as the third argument of forEach.
  class ViewTransitionTypeSet {
    constructor(key = undefined, s, initial) {
      if (key !== secret) throw new TypeError("Illegal constructor");
      s.typeValues = new Set(initial);
      sets.set(this, s);
    }
    get size() { return typeState(this).typeValues.size; }
    entries() { return typeState(this).typeValues.entries(); }
    keys() { return typeState(this).typeValues.keys(); }
    values() { return typeState(this).typeValues.values(); }
    forEach(callback, thisArg = undefined) {
      const values = typeState(this).typeValues;
      if (typeof callback !== "function") throw new TypeError("Expected callback");
      values.forEach(value => Reflect.apply(callback, thisArg, [value, value, this]));
    }
    add(value) {
      if (!arguments.length) throw new TypeError("Missing type");
      const values = typeState(this).typeValues;
      const name = typeName(value);
      if (!values.has(name)) {
        values.add(name);
        publish(this);
      }
      return this;
    }
    has(value) {
      if (!arguments.length) throw new TypeError("Missing type");
      return typeState(this).typeValues.has(typeName(value));
    }
    delete(value) {
      if (!arguments.length) throw new TypeError("Missing type");
      const removed = typeState(this).typeValues.delete(typeName(value));
      if (removed) publish(this);
      return removed;
    }
    clear() {
      const values = typeState(this).typeValues;
      if (values.size) {
        values.clear();
        publish(this);
      }
    }
  }
  Object.defineProperty(ViewTransitionTypeSet.prototype, Symbol.iterator,
    {value: ViewTransitionTypeSet.prototype.values, configurable: true, writable: true});
  function cleanup(s) {
    if (s.done) return;
    s.done = true;
    cancel(s.timeout);
    cancel(s.end);
    s.changes?.disconnect();
    if (s.root && byRoot.get(s.root) === s) {
      byRoot.delete(s.root);
      host("clear", s.root);
    }
  }
  function finish(s) {
    if (!s.updated || s.pending || !(s.ended || s.done)) return;
    cleanup(s);
    if (s.failed) s.finished.reject(s.error);
    else s.finished.resolve();
  }
  function skip(s, reason) {
    if (s.done) return;
    cleanup(s);
    s.ready.reject(reason);
    finish(s);
  }
  function reason(name) { return new DOMException("The view transition was skipped", name); }
  class ViewTransition {
    constructor(key = undefined) {
      if (key !== secret) throw new TypeError("Illegal constructor");
    }
    get transitionRoot() { return state(this).root; }
    get ready() { return transitionPromise(this, "ready"); }
    get updateCallbackDone() { return transitionPromise(this, "update"); }
    get finished() { return transitionPromise(this, "finished"); }
    get types() { return state(this).types; }
    skipTransition() { skip(state(this), reason("AbortError")); }
    waitUntil(promise) {
      if (arguments.length === 0) throw new TypeError("Missing promise");
      const s = state(this);
      if (s.done) return;
      s.pending++;
      function release() { s.pending--; finish(s); }
      Promise.resolve(promise).then(release, release);
    }
  }
  // A Promise-valued Web IDL getter rejects on a brand check failure.
  function transitionPromise(receiver, key) {
    const s = data.get(receiver);
    return s ? s[key].promise : Promise.reject(new TypeError("Illegal invocation"));
  }
  for (const ctor of [ViewTransition, ViewTransitionTypeSet]) {
    Object.defineProperty(ctor.prototype, Symbol.toStringTag, {value: ctor.name, configurable: true});
    for (const key of Object.getOwnPropertyNames(ctor.prototype)) {
      if (key !== "constructor") Object.defineProperty(ctor.prototype, key, {enumerable: true});
    }
  }
  function rootOf(owner) {
    return owner.nodeType === 9 ? owner.documentElement : owner;
  }
  function active() {
    return byRoot.get(rootOf(this))?.transition ?? null;
  }
  function valid(s) {
    const root = s.root;
    if (!root || !root.isConnected || root.ownerDocument !== document ||
        (root === document.documentElement) !== s.document || !host("valid", root)) return false;
    const names = new Set();
    // A display:none subtree cannot produce a named capture. Automatic
    // names are per element and do not collide with author identifiers.
    const nodes = [root];
    while (nodes.length) {
      const node = nodes.pop();
      const style = getComputedStyle(node);
      const display = style.display;
      if (display === "none") continue;
      const name = style.viewTransitionName;
      if (name && display !== "contents" && !["none","match-element","auto"].includes(name)) {
        if (names.has(name)) return false;
        names.add(name);
      }
      if (style.contentVisibility === "hidden") continue;
      for (let el = node.lastElementChild; el; el = el.previousElementSibling) nodes.push(el);
    }
    return true;
  }
  function run(s, callback) {
    if (!s.done) {
      if (!valid(s) || !host("capture", s.root)) skip(s, reason("InvalidStateError"));
      else s.timeout = later(() => skip(s, reason("TimeoutError")), 4000);
    }
    // Even an already skipped transition must invoke its callback once,
    // and updateCallbackDone always reflects the callback's own outcome.
    let result;
    try { result = callback?.(); }
    catch (e) { result = Promise.reject(e); }
    Promise.resolve(result).then(() => {
      cancel(s.timeout);
      s.updated = true;
      s.update.resolve();
      if (s.done) return finish(s);
      if (!valid(s)) return skip(s, reason("InvalidStateError"));
      const duration = host("play", s.root, 250);
      const end = () => { if (!s.done) { s.ended = true; finish(s); } };
      if (duration !== 0 && typeof MutationObserver === "function") {
        s.changes = new MutationObserver(() => {
          if (!s.done && host("obscured", s.root)) end();
        });
        s.changes.observe(s.root,{subtree:true,attributes:true,childList:true});
      }
      s.ready.resolve();
      if (duration === 0) {
        // Keep the pseudos through the next update of rendering. Queue
        // cleanup after the frame's other callbacks and their DOM tasks.
        requestAnimationFrame(() => { s.end = later(end, 0); });
      } else if (duration > 0) {
        s.end = later(end, duration);
      }
    }, error => {
      s.failed = s.updated = true;
      s.error = error;
      s.update.reject(error);
      if (!s.done) skip(s, error);
      else finish(s);
    });
  }
  function start(options) {
    let callback;
    let types = [];
    if (typeof options === "function") callback = options;
    else if (options != null) {
      if (typeof options !== "object") throw new TypeError("Expected view transition options");
      const values = options.types;
      if (values != null) {
        if (typeof values[Symbol.iterator] !== "function") throw new TypeError("Expected a sequence");
        types = Array.from(values, typeName);
      }
      callback = options.update;
      if (callback != null && typeof callback !== "function") throw new TypeError("Expected an update callback");
    }
    const root = rootOf(this);
    const previous = byRoot.get(root);
    if (previous) skip(previous, reason("AbortError"));
    const transition = new ViewTransition(secret);
    const s = {root, transition, document:this.nodeType === 9 || root === document.documentElement,
      ready:Promise.withResolvers(), update:Promise.withResolvers(), finished:Promise.withResolvers(), pending:0};
    data.set(transition, s);
    s.types = new ViewTransitionTypeSet(secret, s, types);
    if (root) {
      byRoot.set(root, s);
      publish(s.types);
    }
    later(() => run(s, callback), 0);
    return transition;
  }
  const pageEvents = new WeakMap();
  function eventState(event) {
    const value = pageEvents.get(event);
    if (!value) throw new TypeError("Illegal invocation");
    return value;
  }
  function initPageEvent(event, init, swap) {
    const transition = init?.viewTransition ?? null;
    if (transition !== null && !data.has(transition)) throw new TypeError("Expected a ViewTransition");
    pageEvents.set(event, {transition, activation: swap ? init?.activation ?? null : null});
  }
  class PageSwapEvent extends Event {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("Missing event type");
      super(type, init);
      initPageEvent(this, init, true);
    }
    get viewTransition() { return eventState(this).transition; }
    get activation() { return eventState(this).activation; }
    get [Symbol.toStringTag]() { return "PageSwapEvent"; }
  }
  class PageRevealEvent extends Event {
    constructor(type, init = {}) {
      if (!arguments.length) throw new TypeError("Missing event type");
      super(type, init);
      initPageEvent(this, init, false);
    }
    get viewTransition() { return eventState(this).transition; }
    get [Symbol.toStringTag]() { return "PageRevealEvent"; }
  }
  function navigationEvent(kind, types, next, mode) {
    const outgoing = kind === "pageswap";
    let transition = null;
    if (types !== null) {
      const root=document.documentElement;
      const previous=byRoot.get(root);
      if (previous) skip(previous,reason("AbortError"));
      transition = new ViewTransition(secret);
      const s = {root,transition,document:true,ready:Promise.withResolvers(),
        update:Promise.withResolvers(),finished:Promise.withResolvers(),pending:0};
      data.set(transition,s);
      s.types=new ViewTransitionTypeSet(secret,s,types);
      byRoot.set(root,s);
      publish(s.types);
    }
    const activation=next==null?null:Object.freeze({
      from:globalThis.navigation.currentEntry,entry:Object.freeze({url:next,sameDocument:false}),
      navigationType:mode
    });
    return outgoing ? new PageSwapEvent(kind,{viewTransition:transition,activation})
                    : new PageRevealEvent(kind,{viewTransition:transition});
  }
  function completeNavigation(event, outgoing) {
    const transition=eventState(event).transition;
    if (!transition) return false;
    const s=state(transition);
    s.updated=true;
    s.update.resolve();
    if (s.done) { finish(s); return false; }
    if (!valid(s)) { skip(s,reason("InvalidStateError")); return false; }
    if (outgoing) return true;
    const duration=host("play",s.root,250);
    s.ready.resolve();
    const end=()=>{s.ended=true;finish(s);};
    if (duration>0) s.end=later(end,duration);
    else requestAnimationFrame(()=>{s.end=later(end,0);});
    return true;
  }
  return {ViewTransition, ViewTransitionTypeSet, start, active, PageSwapEvent,
    PageRevealEvent, navigationEvent, completeNavigation};
}
