(host) => {
  "use strict";
  const secret=Symbol(),eventData=new WeakMap();
  const later=setTimeout.bind(globalThis);
  const encode=new TextEncoder();
  const length=s=>encode.encode(s).byteLength;
  const invalid=(message)=>{throw new TypeError(message)};
  function text(value) {
    if(typeof value==="symbol")invalid("A string was expected");
    return String(value).toWellFormed();
  }
  function object(value){return value!==null && Object(value)===value}
  function dictionary(o){
    if(o==null)return {};
    if(!object(o))invalid("Expected an options dictionary");
    return o;
  }
  function item(input) {
    const o=dictionary(input), record={};
    const name=o.name, value=o.value;
    if(name!==undefined)record.name=text(name);
    if(value!==undefined)record.value=text(value);
    return record;
  }
  class CookieChangeEvent extends Event {
    constructor(type, init={}) {
      if(!arguments.length)invalid("Missing event type");
      super(type,init);
      const o=dictionary(init);
      const list=values=>Object.freeze(values===undefined?[]:Array.from(values,item));
      eventData.set(this,{changed:list(o.changed),deleted:list(o.deleted)});
    }
    get changed(){return eventData.get(this).changed}
    get deleted(){return eventData.get(this).deleted}
  }
  function requireStore(receiver){
    if(receiver!==cookieStore)invalid("Expected CookieStore");
  }
  function query(first,opts) {
    let name,url;
    if (opts!=null && !object(opts))name=text(opts);
    else {
      const options=dictionary(opts);
      const n=options.name;
      if(n!==undefined)name=text(n);
      const u=options.url;
      if(u!==undefined)url=text(u);
    }
    if(first && name===undefined && url===undefined)invalid("Missing cookie selector");
    const all=host("list",url);
    const values=[];
    for (const [n,v] of all) {
      if(name!==undefined && n!==name) continue;
      const pair={name:n,value:v};
      if(first)return pair;
      values.push(pair);
    }
    return first?null:values;
  }
  function trim(s){return s.replace(/^[\t ]+|[\t ]+$/g,"")}
  function write(o,remove) {
    let name=o.name;
    if(name===undefined)invalid("Missing cookie name");
    name=trim(text(name));
    let value=remove ? (name===""?"deleted":"") : o.value;
    if(value===undefined)invalid("Missing cookie value");
    value=trim(text(value));
    if(/[\x00-\x08\x0a-\x1f\x7f;]/.test(name+value) || name.includes("=") ||
       (!name && (!value || value.includes("=") || /^__(?:secure|host|http)-/i.test(value))) ||
       /^__(?:host-)?http-/i.test(name) || length(name)+length(value)>4096)invalid("Invalid cookie");
    const domain=o.domain;
    const hostOnly=domain==null;
    const d=hostOnly?null:text(domain);
    if(!hostOnly && (!d || /^__host-/i.test(name) || d.startsWith(".") ||
         /[\x00-\x20\x7f;\/]/.test(d) || length(d)>1024))invalid("Invalid cookie domain");
    const rawPath=o.path;
    const path=rawPath===undefined?"/":text(rawPath);
    if ((path&&!path.startsWith("/")) || /[\x00-\x1f\x7f;]/.test(path) || length(path)>1024 ||
        (path!=="/"&&/^__host-/i.test(name)))invalid("Invalid cookie path");
    if(o.partitioned)throw new DOMException("Partitioned storage is unavailable","NotSupportedError");
    const rawMode=remove?undefined:o.sameSite;
    const mode=rawMode===undefined?"strict":text(rawMode);
    if(!["strict","lax","none"].includes(mode))invalid("Invalid sameSite");
    const expiry=remove?null:o.expires;
    const lifetime=remove?0:o.maxAge;
    if(expiry!=null&&lifetime!=null)invalid("Conflicting cookie expiry options");
    const age=expiry!=null?Math.ceil((+expiry-Date.now())/1000):lifetime==null?null:Math.trunc(+lifetime);
    if(age!==null&&!Number.isFinite(age))invalid("Invalid cookie expiry");
    host("write",name,value,d,path,mode,age);
    observe();
  }
  let listener=null;
  function change(event){if(listener)listener.call(cookieStore,event)}
  class CookieStore extends EventTarget{
    constructor(...args){if(args[0]!==secret)throw new TypeError("Illegal constructor");super()}
    async get(options=undefined){requireStore(this);return query(true,options)}
    async getAll(options=undefined){requireStore(this);return query(false,options)}
    async set(first,...more) {
      requireStore(this);
      if(!arguments.length)invalid("Missing cookie");
      write(more.length?{name:text(first),value:text(more[0])}:dictionary(first),false);
    }
    async delete(first) {
      requireStore(this);
      if(!arguments.length)invalid("Missing cookie");
      write(object(first)?first:{name:text(first)},true);
    }
    get onchange(){requireStore(this);return listener}
    set onchange(next){
      requireStore(this);
      if(typeof next!=="function"){
        if(listener)this.removeEventListener("change",change);
        listener=null;
      }else{
        if(!listener)this.addEventListener("change",change);
        listener=next;
      }
    }
  }
  for(const ctor of [CookieStore,CookieChangeEvent]){
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:ctor.name,configurable:true});
    for(const key of Object.getOwnPropertyNames(ctor.prototype)){
      if(key!=="constructor")Object.defineProperty(ctor.prototype,key,{enumerable:true});
    }
  }
  const cookieStore=new CookieStore(secret);
  let previous=[];
  try{previous=host("list")}catch{}
  function observe() {
    const next=host("list");
    const changed=[],deleted=[];
    const old=new Map(previous),current=new Map(next);
    for(const [name,value] of current)if(old.get(name)!==value)changed.push({name,value});
    for(const [name] of old)if(!current.has(name))deleted.push({name});
    previous=next;
    if(changed.length||deleted.length){
      later(()=>host("emit",cookieStore,new CookieChangeEvent("change",{changed,deleted})),0);
    }
  }
  return {CookieStore,CookieChangeEvent,cookieStore,observe};
}
