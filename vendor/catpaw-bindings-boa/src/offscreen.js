// Evaluated on first access, in the requesting window or worker. The DOM
// allocation stays private. Drawing and pixel conversion use the engine's
// existing canvas implementation.
(function (allocate) {
    const backing = new WeakMap();
    const converted = new WeakSet();
    const transferred = new WeakSet();
    function dimension(x) {
        const integer = Math.trunc(+x);
        if (!Number.isFinite(integer) || integer < 0 || integer > 4294967295)
            throw new TypeError("Invalid canvas dimension");
        return integer;
    }
    function element(self) {
        const c = backing.get(self);
        if (!c) throw new TypeError("Illegal invocation");
        return c;
    }
    class OffscreenCanvas extends EventTarget {
        constructor(width, height) {
            super();
            const w = dimension(width), h = dimension(height);
            const canvas = allocate();
            canvas.width = w;
            canvas.height = h;
            backing.set(this, canvas);
        }
        get width() { return element(this).width; }
        get height() { return element(this).height; }
        set width(w) { element(this).width = dimension(w); }
        set height(h) { element(this).height = dimension(h); }
        getContext(kind, options) {
            if (arguments.length === 0) throw new TypeError("A context type is required");
            const c = element(this);
            const ctx = c.getContext(String(kind), options);
            if (!ctx || converted.has(ctx)) return ctx;
            Object.defineProperty(ctx, "canvas", { configurable:true, value:this });
            converted.add(ctx);
            return ctx;
        }
        convertToBlob(options = {}) {
            const c = element(this);
            return new Promise((resolve, reject) => {
                if (!c.width || !c.height)
                    return reject(new DOMException("Empty bitmap", "IndexSizeError"));
                c.toBlob(blob => blob ? resolve(blob) : reject(new DOMException("Encoding failed","EncodingError")),
                    options?.type ?? "image/png", options?.quality);
            });
        }
        get [Symbol.toStringTag]() { return "OffscreenCanvas"; }
    }
    const proto = globalThis.CanvasRenderingContext2D.prototype;
    for (const method of ["drawImage","createPattern"]) {
        const original = proto[method];
        if (original) proto[method] = function(source,...args) {
            return original.call(this,backing.get(source) ?? source,...args);
        };
    }
    if (globalThis.HTMLCanvasElement) {
        Object.defineProperty(HTMLCanvasElement.prototype,"transferControlToOffscreen",{
            configurable:true,writable:true,value:function() {
                if (transferred.has(this)) throw new DOMException("Already transferred","InvalidStateError");
                const offscreen = new OffscreenCanvas(this.width,this.height);
                backing.set(offscreen,this);
                transferred.add(this);
                return offscreen;
            }
        });
    }
    return OffscreenCanvas;
})
