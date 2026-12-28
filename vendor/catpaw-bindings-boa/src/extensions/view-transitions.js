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
  function publish(types) {
    const s = sets.get(types);
    if (!s.done && s.root) host("types", s.root, Array.from(types));
  }
  class ViewTransitionTypeSet extends Set {
    constructor(key, s) {
      if (key !== secret) throw new TypeError("Illegal constructor");
      super();
      sets.set(this, s);
    }
    add(value) {
      if (arguments.length === 0) throw new TypeError("Missing type");
      super.add(String(value));
      publish(this);
      return this;
    }
    has(value) {
      if (arguments.length === 0) throw new TypeError("Missing type");
      return super.has(String(value));
    }
    delete(value) {
      if (arguments.length === 0) throw new TypeError("Missing type");
      const removed = super.delete(String(value));
      if (removed) publish(this);
      return removed;
    }
    clear() {
      super.clear();
      publish(this);
    }
    get [Symbol.toStringTag]() { return "ViewTransitionTypeSet"; }
  }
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
    constructor(key) {
      if (key !== secret) throw new TypeError("Illegal constructor");
    }
    get transitionRoot() { return state(this).root; }
    get ready() { return state(this).ready.promise; }
    get updateCallbackDone() { return state(this).update.promise; }
    get finished() { return state(this).finished.promise; }
    get types() { return state(this).types; }
    get [Symbol.toStringTag]() { return "ViewTransition"; }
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
        types = Array.from(values, String);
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
    s.types = new ViewTransitionTypeSet(secret, s);
    for (const value of types) Set.prototype.add.call(s.types, value);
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
  const current = Object.freeze({get url() {return location.href;}, sameDocument:true,
    getState(){return structuredClone(history.state);} });
  const navigation = new EventTarget();
  const source = host("activation");
  const prior = source ? Object.freeze({url:source[0],sameDocument:false}) : null;
  Object.defineProperties(navigation, {
    currentEntry:{get(){return current;},enumerable:true},
    activation:{value:Object.freeze({entry:current,from:prior,navigationType:source?.[1] ?? "push"}),enumerable:true},
    [Symbol.toStringTag]:{value:"Navigation"}
  });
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
      s.types=new ViewTransitionTypeSet(secret,s);
      for(const name of types) Set.prototype.add.call(s.types,name);
      byRoot.set(root,s);
      publish(s.types);
    }
    const activation=next==null?null:Object.freeze({
      from:current,entry:Object.freeze({url:next,sameDocument:false}),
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
  return {ViewTransition, ViewTransitionTypeSet, start, active, navigation, PageSwapEvent,
    PageRevealEvent, navigationEvent, completeNavigation};
}
