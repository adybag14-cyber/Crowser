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
    proto.getContext = function getContext(type, ...rest) {
      if(!arguments.length) throw new TypeError("A context type is required");
      type = `${type}`;
      if (type === "2d") {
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
        return get.call(this, type, converted);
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
  if (name === "HTMLMediaElement") {
    define(proto, "loading", function () {
      return this.getAttribute("loading")?.toLowerCase() === "lazy" ? "lazy" : "eager";
    }, function (v) { this.setAttribute("loading", String(v)); });
    define(proto,"preload",function(){
      const v=this.getAttribute("preload")?.toLowerCase();
      return v === "" || v === "auto" ? "auto" : v === "none" ? "none" : "metadata";
    },function(v){this.setAttribute("preload",String(v));});
    proto.fastSeek = function fastSeek(time) {this.currentTime = Number(time);};
  }
  if (["HTMLImageElement","HTMLScriptElement","HTMLLinkElement","HTMLMediaElement"].includes(name)) {
    define(proto, "crossOrigin", function () {
      const v = this.getAttribute("crossorigin");
      if (v === null) return null;
      return v.toLowerCase() === "use-credentials" ? "use-credentials" : "anonymous";
    }, function (v) {
      if (v == null) this.removeAttribute("crossorigin");
      else this.setAttribute("crossorigin", String(v));
    });
    define(proto, "referrerPolicy", function () {
      const v = (this.getAttribute("referrerpolicy") ?? "").toLowerCase();
      return ["no-referrer","no-referrer-when-downgrade","same-origin","origin","strict-origin",
        "origin-when-cross-origin","strict-origin-when-cross-origin","unsafe-url"].includes(v) ? v : "";
    }, function (v) { this.setAttribute("referrerpolicy", String(v)); });
    if (name !== "HTMLMediaElement") define(proto, "fetchPriority", function () {
      const v = (this.getAttribute("fetchpriority") ?? "").toLowerCase();
      return v === "high" || v === "low" ? v : "auto";
    }, function (v) {this.setAttribute("fetchpriority", String(v));});
  }
  if (name === "HTMLImageElement") {
    define(proto, "loading", function () {
      return this.getAttribute("loading")?.toLowerCase() === "lazy" ? "lazy" : "eager";
    }, function (v) { this.setAttribute("loading", String(v)); });
    define(proto, "decoding", function () {
      const v = this.getAttribute("decoding")?.toLowerCase();
      return v === "sync" || v === "async" ? v : "auto";
    }, function (v) { this.setAttribute("decoding", String(v)); });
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
          const info = imageInfo(img);
          if (info[4] === serial && info[5]) resolve();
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
