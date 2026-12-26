(() => {
  "use strict";
  let handler=null;
  // The worker is initialized before author code. All traffic crosses
  // the worker's own MessagePorts, including the first connect event.
  class SharedWorkerGlobalScope extends WorkerGlobalScope {
    constructor(){ throw new TypeError("Illegal constructor"); }
    get [Symbol.toStringTag]() {return "SharedWorkerGlobalScope";}
  }
  Object.setPrototypeOf(self,SharedWorkerGlobalScope.prototype);
  delete globalThis.DedicatedWorkerGlobalScope;
  delete globalThis.postMessage;
  delete globalThis.onmessage;
  delete globalThis.onmessageerror;
  Object.defineProperty(self,"SharedWorkerGlobalScope",{
    value:SharedWorkerGlobalScope, writable:true,configurable:true,
  });
  Object.defineProperty(self,"onconnect",{
    configurable:true,enumerable:true,get(){return handler;},set(value){
      if(handler)removeEventListener("connect",handler);
      handler=typeof value==="function"?value:null;
      if(handler)addEventListener("connect",handler);
    },
  });
})();
