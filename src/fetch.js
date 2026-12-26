// DevTools request-stage interception for fetch(). Network requests still go
// through the page's own fetch implementation and its origin and transport checks.
(() => {
  if (globalThis.__crowserFetch || !globalThis.fetch) return;
  const original = globalThis.fetch.bind(globalThis);
  let patterns = [], serial = 0;
  const pending = new Map(), out = [];
  function matches(pattern,url,kind="Fetch") {
    if (pattern.requestStage === "Response" || (pattern.resourceType && pattern.resourceType !== kind)) return false;
    const re=Array.from(pattern.urlPattern ?? "*", c=>c==="*" ? ".*" : c==="?" ? "." :
      "\\^$+[](){}.|".includes(c) ? "\\"+c : c).join("");
    return new RegExp("^"+re+"$").test(url);
  }
  function intercepted(input, init = {}) {
    const url=new URL(input?.url ?? String(input),document.baseURI).href;
    if(!patterns.some(p=>matches(p,url))) return original(input,init);
    const id=++serial;
    const method=String(init.method??input?.method??'GET').toUpperCase();
    const headers={};
    new Headers(init.headers??input?.headers??{}).forEach((value,key)=>{headers[key]=value});
    return new Promise((resolve,reject)=>{
      pending.set(id,{input,init,resolve,reject});
      out.push({id,url,method,headers,postData:typeof init.body==="string"?init.body:undefined});
    });
  }
  function resume(id,action,options){
    const entry=pending.get(id);
    if (!entry) throw new Error("Unknown fetch request");
    pending.delete(id);
    const {input,init,resolve,reject}=entry;
    try {
      if(action==="Fetch.failRequest") return reject(new TypeError("Failed to fetch"));
      if(action==="Fetch.fulfillRequest") {
        const headers=(options.responseHeaders??[]).map(h=>[h.name,h.value]);
        const status=options.responseCode??200;
        const body=[204,205,304].includes(status)?null:options.body??"";
        return resolve(new Response(body,{status,headers}));
      }
      const changes={...init};
      if(options.method)changes.method=options.method;
      if(options.postData!==undefined)changes.body=options.postData;
      if(options.headers)changes.headers=options.headers.map(h=>[h.name,h.value]);
      resolve(original(options.url??input,changes));
    } catch(error){reject(error)}
  }
  Object.defineProperty(globalThis,"__crowserFetch",{value:{
    enable(rules){patterns=rules?.length?rules:[{}];globalThis.fetch=intercepted},
    disable(){
      patterns=[];globalThis.fetch=original;
      for(const id of pending.keys())resume(id,"Fetch.continueRequest",{});
    },
    image(url){
      if(!patterns.some(p=>matches(p,url,"Image"))) return false;
      out.push({id:++serial,url,method:"GET",headers:{},resourceType:"Image"});
      return true;
    },
    drain(){return out.splice(0)},
    resume
  }});
})();
