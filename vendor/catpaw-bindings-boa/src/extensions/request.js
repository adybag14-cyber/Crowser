(proto) => {
  // Request objects constructed by script and fetch() are subresource
  // requests. Navigation and reload requests are internal to the loader.
  const method = Object.getOwnPropertyDescriptor(proto, "method").get;
  for (const [key, value] of Object.entries({
    duplex: "half", isHistoryNavigation: false, isReloadNavigation: false
  })) {
    Object.defineProperty(proto, key, {
      enumerable: true, configurable: true,
      get() { method.call(this); return value; }
    });
  }
}
