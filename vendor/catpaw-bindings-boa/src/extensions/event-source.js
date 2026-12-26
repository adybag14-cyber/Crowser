// HTML server-sent events. Consume the browser's Fetch body, with one incremental
// UTF-8 decoder per connection. CR, LF, CRLF and UTF-8 may straddle chunks.
((emit) => {
  "use strict";
  const states = new WeakMap();
  const request = globalThis.fetch.bind(globalThis);
  const base = () => typeof document === "undefined" ? location.href : document.baseURI;
  const state = source => {
    const entry = states.get(source);
    if (!entry) throw new TypeError("Illegal invocation");
    return entry;
  };

  class EventSource extends EventTarget {
    constructor(url, init = {}) {
      super();
      if (arguments.length === 0 || typeof url === "symbol") throw new TypeError("Expected a URL");
      const input = String(url);
      if (init != null && typeof init !== "object" && typeof init !== "function")
        throw new TypeError("Expected an options dictionary");
      const credentials = Boolean(init?.withCredentials);
      let href;
      try {
        href = new URL(input, base()).href;
      } catch {
        throw new DOMException("Invalid event stream URL", "SyntaxError");
      }
      const entry = {href, credentials, status: 0, retry: 3000, last: "",
                     handlers: new Map(), controller: null, timer: null};
      states.set(this, entry);
      // Start after returning the EventTarget so synchronous close() cancels
      // the initial fetch too.
      Promise.resolve().then(() => connect(this, entry));
    }
    get url() { return state(this).href; }
    get withCredentials() { return state(this).credentials; }
    get readyState() { return state(this).status; }
    close() {
      const entry = state(this);
      entry.status = 2;
      if (entry.timer !== null) clearTimeout(entry.timer);
      if (entry.reader) {
        entry.reader.cancel().catch(() => {});
        entry.reader = null;
      }
      if (entry.controller) entry.controller.abort();
    }
    get [Symbol.toStringTag]() { return "EventSource"; }
  }

  for (const [name, value] of [["CONNECTING", 0], ["OPEN", 1], ["CLOSED", 2]])
    for (const obj of [EventSource, EventSource.prototype])
      Object.defineProperty(obj, name, {enumerable: true, value});
  for (const type of ["open", "message", "error"]) {
    Object.defineProperty(EventSource.prototype, "on" + type, {
      configurable: true, enumerable: true,
      get() { return state(this).handlers.get(type)?.callback ?? null; },
      set(fn) {
        const handlers = state(this).handlers;
        const prior = handlers.get(type);
        if (typeof fn !== "function") {
          if (prior) this.removeEventListener(type, prior.listener);
          handlers.delete(type);
        } else if (prior) {
          prior.callback = fn;
        } else {
          const entry = {callback: fn, listener: e => entry.callback.call(this, e)};
          handlers.set(type, entry);
          this.addEventListener(type, entry.listener);
        }
      }
    });
  }
  for (const key of ["url", "withCredentials", "readyState", "close"])
    Object.defineProperty(EventSource.prototype, key, {enumerable: true});

  function end(source, entry, retry) {
    if (entry.status === 2) return;
    entry.controller = null;
    entry.reader = null;
    entry.status = retry ? 0 : 2;
    emit(source,"error");
    if (entry.status === 0)
      entry.timer = setTimeout(() => connect(source, entry), entry.retry);
  }

  async function connect(source, entry) {
    if (entry.status === 2) return;
    entry.timer = null;
    const address=new URL(entry.href);
    if (!["http:","https:","blob:","data:"].includes(address.protocol))
      return end(source,entry,false);
    const headers = {Accept: "text/event-stream"};
    if (entry.last) {
      // Event IDs are Unicode. Headers takes a ByteString, and the wire
      // representation required for Last-Event-ID is UTF-8.
      headers["Last-Event-ID"] = Array.from(new TextEncoder().encode(entry.last),
        byte => String.fromCharCode(byte)).join("");
    }
    try {
      entry.controller = new AbortController();
      const res = await request(entry.href, {
        headers, cache: "no-store", signal: entry.controller.signal,
        credentials: entry.credentials ? "include" : "same-origin", mode: "cors"
      });
      if (entry.status === 2) return;
      const mime = (res.headers.get("content-type") || "").split(";")[0].trim().toLowerCase();
      if (res.status !== 200 || mime !== "text/event-stream") return end(source, entry, false);
      const origin = new URL(res.url || entry.href).origin;
      entry.status = 1;
      emit(source,"open");
      if (entry.status === 2) return;

      let data = [], type = "", id = entry.last;
      function processLine(line) {
        if (line === "") {
          entry.last = id;
          if (data.length) {
            emit(source,type||"message",data.join("\n"),origin,id);
          }
          data = [];
          type = "";
          return;
        }
        const colon = line.indexOf(":");
        if (colon === 0) return;
        const field = colon < 0 ? line : line.slice(0, colon);
        let value = colon < 0 ? "" : line.slice(colon + 1);
        if (value.startsWith(" ")) value = value.slice(1);
        switch (field) {
          case "data": data.push(value); break;
          case "event": type = value; break;
          case "id": if (!value.includes("\0")) id = value; break;
          case "retry":
            if (/^[0-9]+$/.test(value)) entry.retry = Math.min(2147483647, Number(value));
            break;
        }
      }
      let line = "", cr = false;
      const decoder = new TextDecoder("utf-8");
      const reader = res.body?.getReader();
      entry.reader = reader;
      // The read loop reports transport errors. A canceled read must not
      // also become an unhandled rejection on the reader's closed promise.
      if (reader) reader.closed.catch(() => {});
      while (reader && entry.status === 1) {
        const {value, done} = await reader.read();
        if (entry.status !== 1) break;
        const chunk = done ? decoder.decode() : decoder.decode(value, {stream: true});
        let start = 0;
        for (let i = 0; i < chunk.length; i++) {
          const ch = chunk[i];
          if (ch === "\r" || ch === "\n") {
            if (!(cr && ch === "\n")) processLine(line + chunk.slice(start, i));
            if (entry.status === 2) return;
            line = "";
            start = i + 1;
          }
          cr = ch === "\r";
        }
        line += chunk.slice(start);
        if (done) break;
      }
      // Incomplete events at EOF are discarded.
      end(source, entry, true);
    } catch {
      // A failed initial cross-origin fetch is terminal. An open stream
      // or a same-origin network interruption can reconnect.
      const here=typeof location!=="undefined" ? location.origin : new URL(base()).origin;
      end(source,entry,entry.status===1 || here===address.origin);
    }
  }
  return EventSource;
})
