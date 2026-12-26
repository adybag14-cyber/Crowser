(proto, name) => {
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
  if (name === "HTMLImageElement") define(proto, "naturalWidth", () => 0);
  if (name === "HTMLImageElement") define(proto, "naturalHeight", () => 0);
};
