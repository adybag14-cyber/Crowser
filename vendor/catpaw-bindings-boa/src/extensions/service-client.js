// One registration store per owning document. The engine performs script
// validation and scheduling. No registration survives a closed document.
((launch,setResourceHook,scriptInput) => {
  "use strict";
  const registrations=new Map(), clients=new WeakMap(), states=new WeakMap();
  const marker=Symbol(), pending=new Map();
  let serial=0,controlled=null,resolveReady;
  const ready=new Promise(resolve=>{resolveReady=resolve});
  function events(proto,keys) {
    for (const name of keys){
      const handlers=new WeakMap();
      Object.defineProperty(proto,"on"+name,{enumerable:true,configurable:true,
        get(){return handlers.get(this)??null;},
        set(fn){
          if(handlers.has(this))this.removeEventListener(name,handlers.get(this));
          handlers.delete(this);
          if(typeof fn==="function"){handlers.set(this,fn);this.addEventListener(name,fn);}
        }
      });
    }
  }
  function finish(reg) {
    const state=states.get(reg);
    if(!state||state.status==="redundant")return;
    state.status="redundant";
    state.host.terminate();
    if(controlled===reg){controlled=null;setResourceHook(null);container.dispatchEvent(new Event("controllerchange"));}
    for(const [id,pair] of pending){
      if(pair.reg===reg){pending.delete(id);pair.reject(new TypeError("Registration ended"));}
    }
    state.worker.dispatchEvent(new Event("statechange"));
  }
  class ServiceWorker extends EventTarget {
    constructor(key,reg){
      super();
      if(key!==marker)throw new TypeError("Illegal constructor");
      clients.set(this,reg);
    }
    get scriptURL(){return states.get(clients.get(this)).url;}
    get state(){return states.get(clients.get(this)).status;}
    postMessage(data,options=[]) {
      const state=states.get(clients.get(this));
      if(state.status==="redundant")throw new DOMException("Worker ended","InvalidStateError");
      state.host.postMessage(["message",data],options);
    }
    get [Symbol.toStringTag](){return "ServiceWorker";}
  }
  events(ServiceWorker.prototype,["statechange","error"]);
  class ServiceWorkerRegistration extends EventTarget {
    constructor(key,url,scope,options){
      super();
      if(key!==marker)throw new TypeError("Illegal constructor");
      const host=launch(url,scope,options);
      const worker=new ServiceWorker(marker,this);
      const state={url,scope,host,worker,status:"installing",options};
      states.set(this,state);
      host.onerror=e=>{
        worker.dispatchEvent(new Event("error"));
        finish(this);
      };
      host.onmessage=e=>{
        const [type,value,detail]=e.data;
        if(type==="state"){
          if(value==="redundant"){finish(this);return;}
          state.status=value;
          worker.dispatchEvent(new Event("statechange"));
          if(value==="activated" && location.href.startsWith(scope))resolveReady(this);
        }else if(type==="message"){
          const msg=new MessageEvent("message",{data:value,origin:location.origin,ports:e.ports});
          Object.defineProperty(msg,"source",{value:worker});
          container.dispatchEvent(msg);
        }else if(type==="claim" && location.href.startsWith(scope)){
          controlled=this;
          setResourceHook(async (url,destination)=>{
            const reg=controlled;
            if(!reg||!reg.active)return null;
            const target=new URL(url);
            if(destination==="iframe" && (target.origin!==location.origin||!target.href.startsWith(reg.scope)))return null;
            const response=await dispatchFetch(reg,{url:target.href,method:"GET",headers:[],
              mode:destination==="iframe"?"navigate":"no-cors",destination});
            return response===null?null:encodeResponse(response);
          });
          container.dispatchEvent(new Event("controllerchange"));
        }else if(type==="unregister"){
          this.unregister();
        }else if(type==="fetch"||type==="fetch-error"){
          const task=pending.get(value);
          if(!task||task.reg!==this)return;
          pending.delete(value);
          if(type==="fetch-error")task.reject(new TypeError(detail));
          else task.resolve(detail);
        }
      };
    }
    get scope(){return states.get(this).scope;}
    get installing(){const s=states.get(this);return s.status==="installing"?s.worker:null;}
    get waiting(){const s=states.get(this);return s.status==="installed"?s.worker:null;}
    get active(){const s=states.get(this);return ["activating","activated"].includes(s.status)?s.worker:null;}
    get updateViaCache(){return states.get(this).options.updateViaCache??"imports";}
    async unregister(){
      if(registrations.get(this.scope)!==this)return false;
      registrations.delete(this.scope);finish(this);return true;
    }
    async update(){
      const state=states.get(this);
      return create(state.url,{...state.options,scope:this.scope},true);
    }
    get [Symbol.toStringTag](){return "ServiceWorkerRegistration";}
  }
  events(ServiceWorkerRegistration.prototype,["updatefound"]);
  async function create(script,options={},update=false){
    const url=new URL(update?script:scriptInput(script),document.baseURI);
    const scope=options?.scope===undefined?new URL("./",url):new URL(String(options.scope),document.baseURI);
    url.hash="";scope.hash="";
    const old=registrations.get(scope.href);
    if(!update && old && states.get(old).url===url.href && states.get(old).status!=="redundant")return old;
    const reg=new ServiceWorkerRegistration(marker,url.href,scope.href,options);
    if(old)finish(old);
    registrations.set(scope.href,reg);
    queueMicrotask(()=>reg.dispatchEvent(new Event("updatefound")));
    return reg;
  }
  class ServiceWorkerContainer extends EventTarget{
    constructor(key){super();if(key!==marker)throw new TypeError("Illegal constructor");}
    register(url, opts){return create(url,opts);}
    get controller(){return controlled?.active??null;}
    get ready(){return ready;}
    async getRegistration(url=location.href){
      const href=new URL(url,document.baseURI);
      if(href.origin!==location.origin)throw new DOMException("Origin mismatch","SecurityError");
      return [...registrations.values()].filter(reg=>href.href.startsWith(reg.scope))
        .sort((a,b)=>b.scope.length-a.scope.length)[0];
    }
    async getRegistrations(){return [...registrations.values()];}
    startMessages(){}
    get [Symbol.toStringTag](){return "ServiceWorkerContainer";}
  }
  events(ServiceWorkerContainer.prototype,["message","messageerror","controllerchange"]);
  const container=new ServiceWorkerContainer(marker);
  const encodeResponse=JSON.stringify.bind(JSON);
  function dispatchFetch(reg,info) {
    return new Promise((resolve,reject)=>{
      const id=++serial;
      pending.set(id,{reg,resolve,reject});
      try { states.get(reg).host.postMessage(["fetch",id,info]); }
      catch(error) { pending.delete(id);reject(error); }
    });
  }
  const fetchNetwork=globalThis.fetch.bind(globalThis);
  globalThis.fetch=async function fetch(input,options){
    const reg=controlled;
    if(!reg || !reg.active)return fetchNetwork(input,options);
    const request=new Request(input,options);
    if(new URL(request.url).origin!==location.origin || !["GET","HEAD"].includes(request.method))return fetchNetwork(request);
    const result=await dispatchFetch(reg,{url:request.url,method:request.method,headers:Array.from(request.headers),
        mode:request.mode,destination:request.destination});
    if(!result)return fetchNetwork(request);
    const body=[204,205,304].includes(result.status)||request.method==="HEAD"?null:new Uint8Array(result.data);
    return new Response(body,{status:result.status,statusText:result.statusText,headers:result.headers});
  };
  return {ServiceWorker,ServiceWorkerRegistration,ServiceWorkerContainer,container};
})
