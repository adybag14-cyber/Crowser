// One visual viewport per window. Read dimensions when accessed so the
// values also reflect subsequent device emulation and scrolling.
(() => {
  const viewport = new EventTarget();
  const fields = {
    width: () => innerWidth,
    height: () => innerHeight,
    pageLeft: () => scrollX,
    pageTop: () => scrollY,
    offsetLeft: () => 0,
    offsetTop: () => 0,
    scale: () => 1,
  };
  for (const [name, get] of Object.entries(fields))
    Object.defineProperty(viewport, name, { get, configurable: true });
  return viewport;
})();
