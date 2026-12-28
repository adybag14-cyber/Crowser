// A service registration owns a new worker realm. The host callback is
// captured before author code executes and never exported into the realm.
((scope, clientURL) => {
    "use strict";
    const send = self.postMessage.bind(self);
    const receive = self.addEventListener.bind(self);
    const lifecycle = new WeakMap();
    const target = Object.getPrototypeOf(self);
    class ServiceWorkerGlobalScope extends WorkerGlobalScope {
        constructor() {throw new TypeError("Illegal constructor");}
        get [Symbol.toStringTag](){return "ServiceWorkerGlobalScope";}
    }
    Object.setPrototypeOf(self,ServiceWorkerGlobalScope.prototype);
    delete self.DedicatedWorkerGlobalScope;
    delete self.postMessage;
    delete self.close;
    delete self.onmessage;
    class ExtendableEvent extends Event {
        constructor(type,init={}) {super(type,init);lifecycle.set(this,[]);}
        waitUntil(promise) {
            const pending=lifecycle.get(this);
            if(!pending)throw new DOMException("The event has finished","InvalidStateError");
            pending.push(Promise.resolve(promise));
        }
    }
    class ExtendableMessageEvent extends ExtendableEvent {
        constructor(type,init={}) {
            super(type,init);
            Object.defineProperties(this,{
                data:{value:init.data===undefined?null:init.data},
                source:{value:init.source??null}, origin:{value:init.origin??""},
                ports:{value:Object.freeze(Array.from(init.ports??[]))},lastEventId:{value:""}
            });
        }
    }
    const responses=new WeakMap();
    class FetchEvent extends ExtendableEvent {
        constructor(type,init={}) {
            super(type,init);
            if(!(init.request instanceof Request))throw new TypeError("Request required");
            Object.defineProperties(this,{
                request:{value:init.request},clientId:{value:init.clientId??""},
                resultingClientId:{value:init.resultingClientId??""},preloadResponse:{value:Promise.resolve(undefined)}
            });
        }
        respondWith(value){
            if(responses.has(this)||!lifecycle.has(this))throw new DOMException("Response already set","InvalidStateError");
            const pending=Promise.resolve(value);
            responses.set(this,pending);
            this.waitUntil(pending);
            this.stopImmediatePropagation();
        }
    }
    const secret=Symbol();
    class Client{
        constructor(key){if(key!==secret)throw new TypeError("Illegal constructor");}
        get url(){return clientURL;}
        get id(){return "client-1";}
        get type(){return "window";}
        get frameType(){return "top-level";}
        postMessage(value,options=[]){send(["message",value],options);}
    }
    class WindowClient extends Client{
        get visibilityState(){return "visible";}
        get focused(){return false;}
    }
    const client=new WindowClient(secret);
    const clients={
        async get(id){return String(id)===client.id?client:undefined;},
        async matchAll(options={}){return options.type && !["all","window"].includes(options.type) ? [] : [client];},
        async claim(){
            if(clientURL.startsWith(scope))send(["claim"]);
        }
    };
    const registration=Object.freeze({scope,async unregister(){send(["unregister"]);return true;}});
    for (const [name,value] of Object.entries({ServiceWorkerGlobalScope,ExtendableEvent,
        ExtendableMessageEvent,FetchEvent,Client,WindowClient,clients,registration,
        skipWaiting:async function skipWaiting(){}})){
        Object.defineProperty(self,name,{value,configurable:true});
    }
    for(const name of ["install","activate","message","fetch","messageerror"]){
        let fn=null;
        Object.defineProperty(self,"on"+name,{configurable:true,enumerable:true,
            get:()=>fn,set(value){
                if(fn)removeEventListener(name,fn);
                fn=typeof value==="function"?value:null;
                if(fn)receive(name,fn);
            }});
    }
    async function deliver(event){
        const tasks=lifecycle.get(event);
        try {
            dispatchEvent(event);
            for(let i=0;i<tasks.length;) {
                const added=tasks.slice(i);i=tasks.length;
                await Promise.all(added);
            }
        } finally {lifecycle.delete(event);}
    }
    receive("message",event=>{
        if(event instanceof ExtendableMessageEvent)return;
        event.stopImmediatePropagation();
        const [kind,body,info]=event.data;
        if(kind==="message"){
            void deliver(new ExtendableMessageEvent("message",{
                data:body,source:client,origin:new URL(clientURL).origin,ports:event.ports
            }));
        }else if(kind==="fetch"){
            (async()=>{
                try{
                    const navigation=info.mode==="navigate";
                    const request=new Request(info.url,{method:info.method,headers:info.headers,mode:navigation?"same-origin":info.mode});
                    if(navigation)Object.defineProperty(request,"mode",{value:"navigate"});
                    if(info.destination)Object.defineProperty(request,"destination",{value:info.destination});
                    const ev=new FetchEvent("fetch",{request,clientId:navigation?"":client.id,
                        resultingClientId:navigation?"reserved-"+String(body):""});
                    await deliver(ev);
                    if(!responses.has(ev)){send(["fetch",body,null]);return;}
                    const reply=await responses.get(ev);
                    if(!(reply instanceof Response))throw new TypeError("respondWith requires a Response");
                    const data=new Uint8Array(await reply.arrayBuffer());
                    if(data.length>4*1024*1024)throw new RangeError("Worker response too large");
                    send(["fetch",body,{status:reply.status,statusText:reply.statusText,headers:Array.from(reply.headers),data:Array.from(data)}]);
                }catch(e){send(["fetch-error",body,String(e)]);}
            })();
        }
    });
    return async function start(){
        try {
            await deliver(new ExtendableEvent("install"));
            send(["state","installed"]);
            send(["state","activating"]);
            await deliver(new ExtendableEvent("activate"));
            send(["state","activated"]);
        } catch(error) {
            send(["state","redundant",String(error)]);
        }
    };
})
