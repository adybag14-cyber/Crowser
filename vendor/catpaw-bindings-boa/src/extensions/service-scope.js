// A service registration owns a new worker realm. The host callback is
// captured before author code executes and never exported into the realm.
((scope, clientURL) => {
    "use strict";
    const send = self.postMessage.bind(self);
    const receive = self.addEventListener.bind(self);
    const lifecycle = new WeakMap();
    class ServiceWorkerGlobalScope extends WorkerGlobalScope {
        constructor() {throw new TypeError("Illegal constructor");}
        get [Symbol.toStringTag](){return "ServiceWorkerGlobalScope";}
    }
    Object.setPrototypeOf(self,ServiceWorkerGlobalScope.prototype);
    delete self.DedicatedWorkerGlobalScope;
    delete self.postMessage;
    delete self.close;
    delete self.onmessage;
    const messages=new WeakMap(),fetches=new WeakMap(),responses=new WeakMap();
    function state(map,object){
        if(!map.has(object))throw new TypeError("Illegal invocation");
        return map.get(object);
    }
    function required(args){
        if(!args.length)throw new TypeError("Missing argument");
    }
    function globalReceiver(receiver){
        if(receiver!==self && receiver!==undefined)throw new TypeError("Illegal invocation");
    }
    class ExtendableEvent extends Event {
        constructor(type,init={}) {
            required(arguments);
            super(type,init);
            lifecycle.set(this,null);
        }
        waitUntil(promise) {
            required(arguments);
            const pending=state(lifecycle,this);
            if(!pending)throw new DOMException("Event is not active","InvalidStateError");
            pending.push(Promise.resolve(promise));
        }
    }
    class ExtendableMessageEvent extends ExtendableEvent {
        constructor(type,init={}) {
            required(arguments);
            super(type,init);
            messages.set(this,{data:init?.data??null,
                source:init?.source??null, origin:String(init?.origin??""),
                ports:Object.freeze(Array.from(init?.ports??[])),lastEventId:String(init?.lastEventId??"")});
        }
        get data(){return state(messages,this).data;}
        get source(){return state(messages,this).source;}
        get origin(){return state(messages,this).origin;}
        get ports(){return state(messages,this).ports;}
        get lastEventId(){return state(messages,this).lastEventId;}
    }
    class FetchEvent extends ExtendableEvent {
        constructor(type,init) {
            super(type,init);
            if(!(init?.request instanceof Request))throw new TypeError("Request required");
            fetches.set(this,{request:init.request,clientId:String(init.clientId??""),
                resultingClientId:String(init.resultingClientId??""),replacesClientId:String(init.replacesClientId??""),
                preloadResponse:Promise.resolve(init.preloadResponse),handled:Promise.resolve(init.handled)});
        }
        get request(){return state(fetches,this).request;}
        get clientId(){return state(fetches,this).clientId;}
        get resultingClientId(){return state(fetches,this).resultingClientId;}
        get replacesClientId(){return state(fetches,this).replacesClientId;}
        get preloadResponse(){
            return fetches.get(this)?.preloadResponse??Promise.reject(new TypeError("Illegal invocation"));
        }
        get handled(){
            return fetches.get(this)?.handled??Promise.reject(new TypeError("Illegal invocation"));
        }
        respondWith(value){
            required(arguments);
            state(fetches,this);
            if(responses.has(this)||!this.eventPhase||!lifecycle.get(this))
                throw new DOMException("The fetch event is not dispatching","InvalidStateError");
            const pending=Promise.resolve(value);
            responses.set(this,pending);
            this.waitUntil(pending);
            this.stopImmediatePropagation();
        }
    }
    const secret=Symbol(),clientSet=new WeakMap(),ancestors=Object.freeze([]);
    let claimed=false,workerState="installing",clientId;
    class Client{
        constructor(key=undefined){
            if(key!==secret)throw new TypeError("Illegal constructor");
            clientSet.set(this,clientURL);
        }
        get url(){return state(clientSet,this);}
        get id(){state(clientSet,this);return clientId??=crypto.randomUUID();}
        get type(){state(clientSet,this);return "window";}
        get frameType(){state(clientSet,this);return "top-level";}
        postMessage(value,options=[]){
            state(clientSet,this);
            required(arguments);
            send(["message",value],options);
        }
    }
    class WindowClient extends Client{
        get visibilityState(){state(clientSet,this);return "visible";}
        get focused(){state(clientSet,this);return false;}
        get ancestorOrigins(){state(clientSet,this);return ancestors;}
        async focus(){
            state(clientSet,this);
            throw new DOMException("User activation required","InvalidAccessError");
        }
    }
    function checkClients(receiver){
        if(receiver!==clients)throw new TypeError("Illegal invocation");
    }
    class Clients {
        constructor(key=undefined){if(key!==secret)throw new TypeError("Illegal constructor");}
        async get(id){
            checkClients(this);
            required(arguments);
            return String(id)===client.id?new WindowClient(secret):undefined;
        }
        async matchAll(options={}){
            checkClients(this);
            const type=options?.type??"window";
            if(!["window","worker","sharedworker","all"].includes(type))throw new TypeError("Invalid client type");
            const visible=claimed||options?.includeUncontrolled;
            return Object.freeze(visible&&(type==="window"||type==="all")?[new WindowClient(secret)]:[]);
        }
        async openWindow(url){
            checkClients(this);
            required(arguments);
            if(new URL(url,location.href).protocol==="about:")throw new TypeError("Cannot open an about URL");
            throw new DOMException("User activation required","InvalidAccessError");
        }
        async claim(){
            checkClients(this);
            if(workerState!=="activating"&&workerState!=="activated")
                throw new DOMException("Worker is not active","InvalidStateError");
            if(clientURL.startsWith(scope)){claimed=true;send(["claim"]);}
        }
    }
    const clients=new Clients(secret),client=new WindowClient(secret);
    const preload={enabled:false,headerValue:"true"};
    let cacheMode="imports",unregistered=false,local;
    function expose(ctor){
        const proto=ctor.prototype;
        Object.defineProperty(proto,Symbol.toStringTag,{value:ctor.name,configurable:true});
        for(const name of Object.getOwnPropertyNames(proto)){
            if(name!=="constructor")Object.defineProperty(proto,name,{enumerable:true});
        }
        Object.defineProperty(self,ctor.name,{value:ctor,writable:true,configurable:true});
    }
    for(const ctor of [ServiceWorkerGlobalScope,ExtendableEvent,ExtendableMessageEvent,FetchEvent,Client,WindowClient,Clients])expose(ctor);

    // The running worker represents the registration on the other side
    // of the host channel. Accessing it must never launch a nested worker.
    function localRegistration(){
        if(local)return local;
        function check(value,expected){
            if(value!==expected)throw new TypeError("Illegal invocation");
        }
        function change(manager,name,value){
            check(manager,preloadManager);
            if(!registration.active)throw new DOMException("No active service worker","InvalidStateError");
            send(["preload",name,value]);
            preload[name]=value;
        }
        class NavigationPreloadManager {
            constructor(key=undefined){if(key!==secret)throw new TypeError("Illegal constructor");}
            async enable(){change(this,"enabled",true);}
            async disable(){change(this,"enabled",false);}
            async getState(){check(this,preloadManager);return {...preload};}
            async setHeaderValue(value){
                required(arguments);
                const text=String(value);
                if(/[\0\r\n\u0100-\uffff]/.test(text))throw new TypeError("Invalid header value");
                change(this,"headerValue",text);
            }
        }
        class ServiceWorker extends EventTarget {
            constructor(key=undefined){super();if(key!==secret)throw new TypeError("Illegal constructor");}
            get scriptURL(){check(this,worker);return location.href;}
            get state(){check(this,worker);return workerState;}
            postMessage(value,options=[]){
                check(this,worker);
                required(arguments);
                const channel=new MessageChannel();
                channel.port1.onmessage=e=>{
                    channel.port1.close();
                    void deliver(new ExtendableMessageEvent("message",{
                        data:e.data,source:worker,origin:location.origin,ports:e.ports
                    }));
                };
                channel.port2.postMessage(value,options);
            }
        }
        class ServiceWorkerRegistration extends EventTarget {
            constructor(key=undefined){super();if(key!==secret)throw new TypeError("Illegal constructor");}
            get scope(){check(this,registration);return scope;}
            get updateViaCache(){check(this,registration);return cacheMode;}
            get installing(){check(this,registration);return workerState==="installing"?worker:null;}
            get waiting(){check(this,registration);return workerState==="installed"?worker:null;}
            get active(){check(this,registration);return ["activating","activated"].includes(workerState)?worker:null;}
            get navigationPreload(){check(this,registration);return preloadManager;}
            async unregister(){
                check(this,registration);
                if(unregistered)return false;
                unregistered=true;
                send(["unregister"]);
                return true;
            }
            async update(){
                check(this,registration);
                if(workerState==="installing"||unregistered)throw new DOMException("Cannot update registration","InvalidStateError");
                send(["update"]);
                return this;
            }
        }
        const registration=new ServiceWorkerRegistration(secret);
        const worker=new ServiceWorker(secret),preloadManager=new NavigationPreloadManager(secret);
        for(const [target,name] of [[worker,"statechange"],[worker,"error"],[registration,"updatefound"]]){
            let listener=null;
            const key="on"+name;
            const handlers={
                get [key](){check(this,target);return listener;},
                set [key](value){
                    check(this,target);
                    if(listener)target.removeEventListener(name,listener);
                    listener=typeof value==="function"?value:null;
                    if(listener)target.addEventListener(name,listener);
                }
            };
            Object.defineProperty(Object.getPrototypeOf(target),key,Object.getOwnPropertyDescriptor(handlers,key));
        }
        local={registration,worker,ServiceWorker,ServiceWorkerRegistration,NavigationPreloadManager};
        for(const ctor of [ServiceWorker,ServiceWorkerRegistration,NavigationPreloadManager]){
            const proto=ctor.prototype;
            Object.defineProperty(proto,Symbol.toStringTag,{value:ctor.name,configurable:true});
            for(const key of Object.getOwnPropertyNames(proto)){
                if(key!=="constructor")Object.defineProperty(proto,key,{enumerable:true});
            }
        }
        return local;
    }
    for(const name of ["ServiceWorker","ServiceWorkerRegistration","NavigationPreloadManager"]){
        Object.defineProperty(self,name,{
            configurable:true,
            get(){
                const value=localRegistration()[name];
                Object.defineProperty(self,name,{value,configurable:true,writable:true});
                return value;
            },
            set(value){Object.defineProperty(this,name,{value,configurable:true,writable:true});}
        });
    }
    const globals={
        get clients(){globalReceiver(this);return clients;},
        get registration(){globalReceiver(this);return localRegistration().registration;},
        get serviceWorker(){globalReceiver(this);return localRegistration().worker;},
        async skipWaiting(){globalReceiver(this);}
    };
    Object.defineProperties(self,Object.getOwnPropertyDescriptors(globals));
    for(const name of ["install","activate","message","fetch","messageerror"]){
        let fn=null;
        const key="on"+name;
        const accessors={
            get [key](){globalReceiver(this);return fn;},
            set [key](value){
                globalReceiver(this);
                if(fn)removeEventListener(name,fn);
                fn=typeof value==="function"?value:null;
                if(fn)receive(name,fn);
            }
        };
        Object.defineProperty(self,key,Object.getOwnPropertyDescriptor(accessors,key));
    }
    async function deliver(event){
        const tasks=[];
        lifecycle.set(event,tasks);
        try {
            dispatchEvent(event);
            // A callback can extend the lifetime in a microtask queued
            // while handling the event, even with no earlier waitUntil.
            if(!tasks.length)await Promise.resolve();
            for(let i=0;i<tasks.length;) {
                const added=tasks.slice(i);i=tasks.length;
                await Promise.all(added);
            }
        } finally {lifecycle.set(event,null);}
    }
    receive("message",event=>{
        if(event instanceof ExtendableMessageEvent)return;
        event.stopImmediatePropagation();
        const [kind,body,info]=event.data;
        if(kind==="cache-mode"){
            cacheMode=body;
        }else if(kind==="preload"){
            if(body==="enabled"||body==="headerValue")preload[body]=info;
        }else if(kind==="message"){
            void deliver(new ExtendableMessageEvent("message",{
                data:body,source:client,origin:new URL(clientURL).origin,ports:event.ports
            }));
        }else if(kind==="fetch"){
            (async()=>{
                let resolve,reject;
                const handled=new Promise((yes,no)=>{resolve=yes;reject=no;});
                handled.catch(()=>{});
                try{
                    const navigation=info.mode==="navigate";
                    const request=new Request(info.url,{method:info.method,headers:info.headers,mode:navigation?"same-origin":info.mode});
                    if(navigation)Object.defineProperty(request,"mode",{value:"navigate"});
                    if(info.destination)Object.defineProperty(request,"destination",{value:info.destination});
                    const preloadResponse=navigation&&info.preload!=null
                        ?fetch(info.url,{mode:"same-origin",credentials:"include",
                            headers:{"Service-Worker-Navigation-Preload":info.preload}})
                        :Promise.resolve(undefined);
                    preloadResponse.catch(()=>{});
                    const ev=new FetchEvent("fetch",{request,clientId:navigation?"":client.id,
                        handled,preloadResponse,resultingClientId:navigation?"reserved-"+String(body):""});
                    // waitUntil may itself wait for handled. The response is
                    // independent of the event's additional lifetime promises.
                    deliver(ev).catch(()=>{});
                    if(!responses.has(ev)){resolve();send(["fetch",body,null]);return;}
                    const reply=await responses.get(ev);
                    if(!(reply instanceof Response))throw new TypeError("respondWith requires a Response");
                    if(reply.bodyUsed||reply.body?.locked||reply.type==="error")throw new TypeError("Unusable response");
                    resolve();
                    const data=new Uint8Array(await reply.arrayBuffer());
                    if(data.length>4*1024*1024)throw new RangeError("Worker response too large");
                    send(["fetch",body,{status:reply.status,statusText:reply.statusText,headers:Array.from(reply.headers),data:Array.from(data)}]);
                }catch(e){reject(e);send(["fetch-error",body,String(e)]);}
            })();
        }
    });
    function transition(value){
        workerState=value;
        send(["state",value]);
        local?.worker.dispatchEvent(new Event("statechange"));
    }
    return async function start(){
        try {
            await deliver(new ExtendableEvent("install"));
            transition("installed");
            transition("activating");
            await deliver(new ExtendableEvent("activate"));
            transition("activated");
        } catch(error) {
            send(["state","redundant",String(error)]);
        }
    };
})
