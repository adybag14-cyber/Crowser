(proto) => {
  // Cache Storage is a separate lazy entry point. No storage objects
  // are created when the Request prototype alone is materialized.
  if (typeof proto === "function") return cacheInterfaces(proto);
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

  function cacheInterfaces(host) {
    "use strict";
    const key=Symbol(), handles=new WeakMap();
    const RequestClass=Request, fetchRequest=globalThis.fetch.bind(globalThis);
    const getBody=Object.getOwnPropertyDescriptor(Response.prototype,"body")?.get;
    const consume=Response.prototype.arrayBuffer;
    function handle(value) {
      if(!handles.has(value))throw new TypeError("Illegal invocation");
      return handles.get(value);
    }
    function request(input) {
      return input instanceof RequestClass ? input : new RequestClass(input);
    }
    function options(init) {
      if(init!=null && Object(init)!==init)throw new TypeError("Invalid cache query options");
      const method=!!init?.ignoreMethod,search=!!init?.ignoreSearch,vary=!!init?.ignoreVary;
      return [search,method,vary];
    }
    function required(n) {
      if(!n)throw new TypeError("Missing required argument");
    }
    async function prepare(req,response) {
      const entry=host("prepare",req,response);
      const body=getBody ? getBody.call(response) : response.body;
      if(body===null)return [entry,null];
      const bytes=consume.call(response);
      // The reader used to populate the cache owns this stream, even
      // after the read completes. Buffered bodies may finish immediately.
      if(!body.locked)body.getReader();
      return [entry,await bytes];
    }
    async function add(cache,inputs) {
      if(inputs==null || typeof inputs!=="object" && typeof inputs!=="function")
        throw new TypeError("Expected a sequence of requests");
      const requests=[...inputs].map(input=>{
        const req=request(input);
        if(req.method!=="GET" || !/^https?:/.test(req.url))
          throw new TypeError("A cache key must be an HTTP(S) GET request");
        return req;
      });
      const pairs=await Promise.all(requests.map(async req=>{
        const response=await fetchRequest(req);
        if(!response.ok)throw new TypeError("Cache fetch failed");
        return prepare(req,response);
      }));
      host("commit",cache,...pairs.flat());
    }
    class Cache {
      constructor(token=undefined,cache) {
        if(token!==key)throw new TypeError("Illegal constructor");
        handles.set(this,cache);
      }
      async match(input,init={}) {
        required(arguments.length);
        return host("match",handle(this),request(input),...options(init));
      }
      async matchAll(input=undefined,init={}) {
        return Object.freeze(host("matchAll",handle(this),input===undefined?undefined:request(input),...options(init)));
      }
      async keys(input=undefined,init={}) {
        return Object.freeze(host("keys",handle(this),input===undefined?undefined:request(input),...options(init)));
      }
      async delete(input,init={}) {
        required(arguments.length);
        return host("delete",handle(this),request(input),...options(init));
      }
      async add(input) {
        required(arguments.length);
        return add(handle(this),[input]);
      }
      async addAll(inputs) {
        return add(handle(this),inputs);
      }
      async put(input,response) {
        required(arguments.length>=2);
        const cache=handle(this);
        host("commit",cache,...await prepare(request(input),response));
      }
    }
    function check(receiver) {
      if(receiver!==caches)throw new TypeError("Illegal invocation");
    }
    class CacheStorage {
      constructor(token=undefined) {
        if(token!==key)throw new TypeError("Illegal constructor");
      }
      async match(input,init={}) {
        check(this);
        required(arguments.length);
        const req=request(input), flags=options(init), name=init?.cacheName;
        return host("match",name===undefined?undefined:`${name}`,req,...flags);
      }
      async open(name) {
        check(this);
        required(arguments.length);
        return new Cache(key,host("open",`${name}`));
      }
      async has(name) {
        check(this);
        required(arguments.length);
        return host("has",`${name}`);
      }
      async delete(name) {
        check(this);
        required(arguments.length);
        return host("remove",`${name}`);
      }
      async keys() {
        check(this);
        return host("names");
      }
    }
    for(const ctor of [Cache,CacheStorage]){
      Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:ctor.name,configurable:true});
      for(const name of Object.getOwnPropertyNames(ctor.prototype)){
        if(name!=="constructor")Object.defineProperty(ctor.prototype,name,{enumerable:true});
      }
    }
    const caches=new CacheStorage(key);
    return {Cache,CacheStorage,caches};
  }
}
