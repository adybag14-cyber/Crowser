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
  if (name === "HTMLImageElement") {
    for (const [i, k] of ["naturalWidth", "naturalHeight", "complete", "currentSrc"].entries())
      define(proto,k,function(){return imageInfo(this)[i];});
    proto.decode = function decode() {
      const img = this;
      return new Promise((resolve, reject) => {
        const check=()=>{
          img.removeEventListener("load",check);
          img.removeEventListener("error",check);
          if (img.naturalWidth) resolve();
          else reject(new DOMException("Image decoding failed","EncodingError"));
        };
        if(img.complete)check();
        else {
          img.addEventListener("load",check);
          img.addEventListener("error",check);
        }
      });
    };
  }
};
