(Base,invoke) => {
  class MathMLAnchorElement extends Base {
    constructor() { throw new TypeError("Illegal constructor"); }
    get href() { return invoke(this,"href"); }
    set href(v) { invoke(this,"href",v); }
    get target() { return invoke(this,"target"); }
    set target(v) { invoke(this,"target",v); }
    get origin() { return invoke(this,"origin"); }
    get protocol() { return invoke(this,"protocol"); }
    set protocol(v) { invoke(this,"protocol",v); }
    get username() { return invoke(this,"username"); }
    set username(v) { invoke(this,"username",v); }
    get password() { return invoke(this,"password"); }
    set password(v) { invoke(this,"password",v); }
    get host() { return invoke(this,"host"); }
    set host(v) { invoke(this,"host",v); }
    get hostname() { return invoke(this,"hostname"); }
    set hostname(v) { invoke(this,"hostname",v); }
    get port() { return invoke(this,"port"); }
    set port(v) { invoke(this,"port",v); }
    get pathname() { return invoke(this,"pathname"); }
    set pathname(v) { invoke(this,"pathname",v); }
    get search() { return invoke(this,"search"); }
    set search(v) { invoke(this,"search",v); }
    get hash() { return invoke(this,"hash"); }
    set hash(v) { invoke(this,"hash",v); }
    toString() { return invoke(this,"href"); }
  }
  const proto = MathMLAnchorElement.prototype;
  Object.defineProperty(proto, Symbol.toStringTag,
    {configurable: true, value: "MathMLAnchorElement"});
  for (const name of ["href","target","origin","protocol","username","password","host","hostname","port","pathname","search","hash","toString"])
    Object.defineProperty(proto, name, {enumerable: true});
  return MathMLAnchorElement;
}
