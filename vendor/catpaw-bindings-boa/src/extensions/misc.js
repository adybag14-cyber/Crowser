(proto, name, imageInfo) => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable: true, get, set });
  };
  const reflect = (prototype, name, attr = name) => {
    define(
      prototype,
      name,
      function () {
        return this.getAttribute(attr) ?? "";
      },
      function (value) {
        this.setAttribute(attr, String(value));
      },
    );
  };
  // Loading the offscreen constructor installs the transfer operation.
  const canvasProto = proto;
  if (name === "HTMLCanvasElement") {
    const get = proto.getContext;
    const created = new WeakSet();
    proto.getContext = function getContext(type, ...rest) {
      if(!arguments.length) throw new TypeError("A context type is required");
      type = `${type}`;
      if (type === "2d" && !created.has(this)) {
        // Web IDL converts dictionary members in lexicographic order.
        // Evaluate getters once and propagate conversion exceptions.
        const options = rest[0] ?? {};
        const alpha = options.alpha;
        const space = options.colorSpace;
        const colorSpace = space === undefined ? "srgb" : `${space}`;
        if (colorSpace !== "srgb" && colorSpace !== "display-p3")
          throw new TypeError("Invalid canvas color space");
        const components = options.colorType;
        const colorType = components === undefined ? "unorm8" : `${components}`;
        if (colorType !== "unorm8" && colorType !== "float16")
          throw new TypeError("Invalid canvas color type");
        const converted = { alpha: alpha === undefined || !!alpha, colorSpace, colorType,
          desynchronized: !!options.desynchronized, willReadFrequently: !!options.willReadFrequently };
        const context = get.call(this, type, converted);
        if (context) created.add(this);
        return context;
      }
      if(type==="bitmaprenderer"){
        void globalThis.ImageBitmapRenderingContext;
        if(proto.getContext !== getContext) return proto.getContext.call(this,type,...rest);
      }
      return get.call(this,type,...rest);
    };
  }
  if (name === "HTMLCanvasElement")
    define(canvasProto, "transferControlToOffscreen", function () {
      void globalThis.OffscreenCanvas;
      return Object.getOwnPropertyDescriptor(canvasProto, "transferControlToOffscreen")?.value;
    });

  if (name === "HTMLLabelElement") reflect(proto, "htmlFor", "for");
  if (name === "HTMLLabelElement")
    define(proto, "control", function () {
      return this.htmlFor
        ? document.getElementById(this.htmlFor)
        : this.querySelector("input,select,textarea,button,output");
    });
  if (name === "HTMLLinkElement") reflect(proto, "as");
  if (name === "HTMLSourceElement") {
    for (const key of ["srcset", "sizes", "media", "type"]) reflect(proto, key);
  }
  if (["HTMLImageElement","HTMLScriptElement","HTMLLinkElement"].includes(name)) {
    define(proto, "fetchPriority", function () {
      const v = (this.getAttribute("fetchpriority") ?? "").toLowerCase();
      return v === "high" || v === "low" ? v : "auto";
    }, function (v) {this.setAttribute("fetchpriority", String(v));});
  }
  if (name === "HTMLImageElement") {
    for (const [i, k] of ["width", "height"].entries()) {
      const original = Object.getOwnPropertyDescriptor(proto, k);
      Object.defineProperty(proto, k, {
        configurable: true, enumerable: true, set: original?.set,
        get() { return imageInfo(this, true)[i]; },
      });
    }
    for (const [i, k] of ["naturalWidth", "naturalHeight", "complete", "currentSrc"].entries())
      define(proto,k,function(){return imageInfo(this)[i];});
    proto.decode = function decode() {
      const img = this, serial = imageInfo(img)[4];
      return new Promise((resolve, reject) => {
        const fail = () => reject(new DOMException("Image decoding failed", "EncodingError"));
        const check = () => {
          img.removeEventListener("load",check);
          img.removeEventListener("error",check);
          if (imageInfo(img)[4] === serial && img.naturalWidth) resolve();
          else fail();
        };
        // Settle after the synchronous source selection steps. A request
        // which has been superseded does not get the replacement's pixels.
        Promise.resolve().then(() => {
          if (serial !== imageInfo(img)[4]) return fail();
          if (img.complete) return check();
          img.addEventListener("load",check);
          img.addEventListener("error",check);
        }).catch(reject);
      });
    };
  }
};
