// One registration store per owning document. The engine performs script
// validation and scheduling. No registration survives a closed document.
((launch,setResourceHook,scriptInput) => {
  "use strict";
  const registrations=new Map(), clients=new WeakMap(), states=new WeakMap();
  const marker=Symbol(), pending=new Map();
  let serial=0,controlled=null,resolveReady;
  const ready=new Promise(resolve=>{resolveReady=resolve});
  function check(receiver,brand) {
    if(!brand.has(receiver))throw new TypeError("Illegal invocation");
  }
  const containers=new WeakSet();
  function events(ctor,brand,keys) {
    const proto=ctor.prototype;
    Object.defineProperty(proto,Symbol.toStringTag,{value:ctor.name,configurable:true});
    for(const key of Object.getOwnPropertyNames(proto)){
      if(key!=="constructor")Object.defineProperty(proto,key,{enumerable:true});
    }
    for (const name of keys){
      const handlers=new WeakMap();
      const key="on"+name;
      const accessors={
        get [key](){check(this,brand);return handlers.get(this)??null;},
        set [key](fn){
          check(this,brand);
          if(handlers.has(this))this.removeEventListener(name,handlers.get(this));
          handlers.delete(this);
          if(typeof fn==="function"){handlers.set(this,fn);this.addEventListener(name,fn);}
        }
      };
      Object.defineProperty(proto,key,Object.getOwnPropertyDescriptor(accessors,key));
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
    constructor(key=undefined,reg){
      super();
      if(key!==marker)throw new TypeError("Illegal constructor");
      clients.set(this,reg);
    }
    get scriptURL(){return states.get(clients.get(this)).url;}
    get state(){return states.get(clients.get(this)).status;}
    postMessage(data,options=[]) {
      if(!arguments.length)throw new TypeError("Missing message");
      const state=states.get(clients.get(this));
      if(state.status==="redundant")throw new DOMException("Worker ended","InvalidStateError");
      state.host.postMessage(["message",data],options);
    }
  }
  events(ServiceWorker,clients,["statechange","error"]);
  const preloadManagers=new WeakMap();
  function preloadState(manager,active) {
    check(manager,preloadManagers);
    const reg=preloadManagers.get(manager);
    if(active&&!reg.active)throw new DOMException("No active service worker","InvalidStateError");
    return states.get(reg).preload;
  }
  function changePreload(manager,key,value) {
    const preload=preloadState(manager,true);
    const state=states.get(preloadManagers.get(manager));
    state.host.postMessage(["preload",key,value]);
    preload[key]=value;
  }
  class NavigationPreloadManager {
    constructor(key=undefined,reg) {
      if(key!==marker)throw new TypeError("Illegal constructor");
      preloadManagers.set(this,reg);
    }
    async enable(){changePreload(this,"enabled",true);}
    async disable(){changePreload(this,"enabled",false);}
    async getState(){return {...preloadState(this,false)};}
    async setHeaderValue(value){
      if(!arguments.length)throw new TypeError("Missing header value");
      const text=String(value);
      if(/[\0\r\n\u0100-\uffff]/.test(text))throw new TypeError("Invalid header value");
      changePreload(this,"headerValue",text);
    }
  }
  events(NavigationPreloadManager,preloadManagers,[]);
  class ServiceWorkerRegistration extends EventTarget {
    constructor(key=undefined,url,scope,options){
      super();
      if(key!==marker)throw new TypeError("Illegal constructor");
      const host=launch(url,scope,options);
      const worker=new ServiceWorker(marker,this);
      const state={url,scope,host,worker,status:"installing",options,
        preload:{enabled:false,headerValue:"true"}};
      states.set(this,state);
      if(options.updateViaCache!=="imports")host.postMessage(["cache-mode",options.updateViaCache]);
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
              mode:destination==="iframe"?"navigate":"no-cors",destination,
              preload:destination==="iframe"&&state.preload.enabled?state.preload.headerValue:null});
            return response===null?null:encodeResponse(response);
          });
          container.dispatchEvent(new Event("controllerchange"));
        }else if(type==="preload"){
          if(value==="enabled"||value==="headerValue")state.preload[value]=detail;
        }else if(type==="unregister"){
          this.unregister();
        }else if(type==="update"){
          this.update().catch(()=>worker.dispatchEvent(new Event("error")));
        }else if(type==="fetch"||type==="fetch-error"){
          const task=pending.get(value);
          if(!task||task.reg!==this)return;
          pending.delete(value);
          if(type==="fetch-error")task.reject(new TypeError(detail));
          else task.resolve(detail);
        }
      };
    }
    get navigationPreload(){
      const state=states.get(this);
      return state.manager??=new NavigationPreloadManager(marker,this);
    }
    get scope(){return states.get(this).scope;}
    get installing(){const s=states.get(this);return s.status==="installing"?s.worker:null;}
    get waiting(){const s=states.get(this);return s.status==="installed"?s.worker:null;}
    get active(){const s=states.get(this);return ["activating","activated"].includes(s.status)?s.worker:null;}
    get updateViaCache(){return states.get(this).options.updateViaCache??"imports";}
    async unregister(){
      check(this,states);
      if(registrations.get(this.scope)!==this)return false;
      registrations.delete(this.scope);finish(this);return true;
    }
    async update(){
      check(this,states);
      const state=states.get(this);
      return create(state.url,{...state.options,scope:this.scope},true);
    }
  }
  events(ServiceWorkerRegistration,states,["updatefound"]);
  async function create(script,options={},update=false){
    if(options!=null && Object(options)!==options)throw new TypeError("Invalid registration options");
    const input=update?script:scriptInput(script);
    const scopeValue=options?.scope;
    const type=options?.type, mode=options?.updateViaCache;
    options={
      scope:scopeValue===undefined?undefined:`${scopeValue}`,
      type:type===undefined?"classic":`${type}`,
      updateViaCache:mode===undefined?"imports":`${mode}`
    };
    if(!["classic","module"].includes(options.type) || !["imports","all","none"].includes(options.updateViaCache))
      throw new TypeError("Invalid registration options");
    const url=new URL(input,globalThis.document?.baseURI??location.href);
    const scope=options?.scope===undefined?new URL("./",url):new URL(String(options.scope),globalThis.document?.baseURI??location.href);
    url.hash="";scope.hash="";
    const old=registrations.get(scope.href);
    if(!update && old){
      const state=states.get(old);
      if(state.url===url.href && state.options.type===options.type &&
          state.options.updateViaCache===options.updateViaCache && state.status!=="redundant")return old;
    }
    const reg=new ServiceWorkerRegistration(marker,url.href,scope.href,options);
    if(old)finish(old);
    registrations.set(scope.href,reg);
    queueMicrotask(()=>reg.dispatchEvent(new Event("updatefound")));
    return reg;
  }
  class ServiceWorkerContainer extends EventTarget{
    constructor(key=undefined){
      super();
      if(key!==marker)throw new TypeError("Illegal constructor");
      containers.add(this);
    }
    async register(url, opts={}){
      check(this,containers);
      if(!arguments.length)throw new TypeError("Missing script URL");
      return create(url,opts);
    }
    get controller(){check(this,containers);return controlled?.active??null;}
    get ready(){
      if(!containers.has(this))return Promise.reject(new TypeError("Illegal invocation"));
      return ready;
    }
    async getRegistration(url=""){
      check(this,containers);
      const href=new URL(url,globalThis.document?.baseURI??location.href);
      if(href.origin!==location.origin)throw new DOMException("Origin mismatch","SecurityError");
      return [...registrations.values()].filter(reg=>href.href.startsWith(reg.scope))
        .sort((a,b)=>b.scope.length-a.scope.length)[0];
    }
    async getRegistrations(){
      check(this,containers);
      return Object.freeze([...registrations.values()]);
    }
    startMessages(){check(this,containers);}
  }
  events(ServiceWorkerContainer,containers,["message","messageerror","controllerchange"]);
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
  if(typeof document!=="undefined")globalThis.fetch=async function fetch(input,options){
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
  return {ServiceWorker,ServiceWorkerRegistration,ServiceWorkerContainer,NavigationPreloadManager,container};
})
