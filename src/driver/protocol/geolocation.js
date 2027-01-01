// The native provider handles permission checks, scheduling and watch
// lifetimes. Override its signal in this realm only. The shared permission
// store is scoped to a user context and cannot hold a tab's coordinates.
value => {
  const geo = navigator.geolocation;
  if (!geo) return;
  const key = Symbol.for("crowser.webdriver.geolocation");
  if (geo[key]) return geo[key](value);
  if (!value) return;
  const copy = p => {
    const {latitude, longitude, accuracy = 1, altitude = null,
           altitudeAccuracy = null, heading = null, speed = null} = p;
    return {latitude, longitude, accuracy, altitude, altitudeAccuracy, heading, speed};
  };
  const proto = Object.getPrototypeOf(geo);
  for (const name of ["getCurrentPosition","watchPosition"]) {
    const original = proto[name];
    const method = {[name](success, ...args) {
      const [error, options] = args;
      if (typeof success !== "function" || (error != null && typeof error !== "function"))
        return original.call(this, success, error, options);
      const deliver = (pos, failure) => {
        // Permission denied and timeouts take precedence over emulation.
        if (failure && failure.code !== 2) return error?.(failure);
        if (!value) return failure ? error?.(failure) : success(pos);
        if (value.type === "positionUnavailable") {
          return error?.(failure || {code:2,message:"Position unavailable",
            PERMISSION_DENIED:1,POSITION_UNAVAILABLE:2,TIMEOUT:3});
        }
        const coords = copy(value), timestamp = Date.now();
        Reflect.defineProperty(coords, "toJSON", {value:() => copy(coords)});
        Object.freeze(coords);
        const result = {coords,timestamp};
        Reflect.defineProperty(result, "toJSON", {value:() => ({coords:copy(coords),timestamp})});
        success(Object.freeze(result));
      };
      return original.call(this, p => deliver(p), e => deliver(null, e), options);
    }}[name];
    Reflect.defineProperty(proto, name, {value:method});
  }
  Reflect.defineProperty(geo, key, {value:next => { value = next; }});
}
