(host)=>{
  "use strict";
  const token=Symbol(),locks=new WeakMap();
  const later=setTimeout.bind(globalThis),cancel=clearTimeout.bind(globalThis);
  const failure=(name)=>new DOMException(name,name);
  function check(managerObject) {
    if(managerObject!==manager)throw new TypeError("Expected LockManager");
  }
  function info(receiver){
    const item=locks.get(receiver);
    if(!item)throw new TypeError("Expected Lock");
    return item;
  }
  class Lock{
    constructor(...args){
      if(args[0]!==token)throw new TypeError("Illegal constructor");
      locks.set(this,{name:args[1],mode:args[2]});
    }
    get name(){return info(this).name}
    get mode(){return info(this).mode}
  }
  class LockManager {
    constructor(...args){if(args[0]!==token)throw new TypeError("Illegal constructor")}
    request(resource,options,...remaining){
      return new Promise((resolve,reject)=>{
        check(this);
        if (typeof resource==="symbol")throw new TypeError("Invalid lock name");
        const name=String(resource);
        const callback=remaining.length?remaining[0]:options;
        const opts=remaining.length?(options??{}):{};
        if (Object(opts)!==opts)throw new TypeError("Invalid lock options");
        const available=Boolean(opts.ifAvailable);
        const requested=opts.mode;
        const mode=requested===undefined?"exclusive":String(requested);
        if(mode!=="exclusive" && mode!=="shared")throw new TypeError("Invalid lock mode");
        const signal=opts.signal;
        if(signal!==undefined && !(signal instanceof AbortSignal))throw new TypeError("Invalid lock signal");
        const steal=Boolean(opts.steal);
        if(typeof callback!=="function")throw new TypeError("Expected a lock callback");
        if(name.startsWith("-") || (steal && (available || mode!=="exclusive")) ||
           (signal && (steal || available)))throw failure("NotSupportedError");
        if(signal?.aborted){reject(signal.reason);return}
        let done=false, waiting=true, timer, id;
        function finish(f,result){
          if(done)return;
          done=true;
          if(timer!==undefined)cancel(timer);
          if(signal)signal.removeEventListener("abort",abort);
          host("release",name,id);
          f(result);
        }
        function abort(){if(waiting)finish(reject,signal.reason)}
        function notify(action){
          if(done)return;
          if(action==="stolen"){finish(reject,failure("AbortError"));return}
          waiting=false;
          if(timer!==undefined)cancel(timer);
          if(signal)signal.removeEventListener("abort",abort);
          try{
            const result=callback(action==="granted"?new Lock(token,name,mode):null);
            Promise.resolve(result).then(v=>finish(resolve,v),e=>finish(reject,e));
          }catch(e){finish(reject,e)}
        }
        id=host("request",name,mode==="shared",available,steal,notify);
        if(signal)signal.addEventListener("abort",abort,{once:true});
        // A page can disappear while holding a lock. Refresh only while
        // waiting, so a discarded realm cannot block a queued client.
        function refresh(){
          if(!done&&waiting){host("refresh",name);timer=later(refresh,100)}
        }
        timer=later(refresh,100);
      });
    }
    async query(){
      check(this);
      const result={held:[],pending:[]};
      for(const [name,shared,held,clientId] of host("query")){
        result[held?"held":"pending"].push({name,mode:shared?"shared":"exclusive",clientId});
      }
      return result;
    }
  }
  for(const Ctor of [Lock,LockManager]){
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:Ctor.name,configurable:true});
    for(const name of Object.getOwnPropertyNames(Ctor.prototype)){
      if(name!=="constructor")Object.defineProperty(Ctor.prototype,name,{enumerable:true});
    }
  }
  const manager=new LockManager(token);
  return {Lock,LockManager,manager};
}
