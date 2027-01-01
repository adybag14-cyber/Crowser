(host) => {
  "use strict";
  // Navigation state is distinct from history.state. Each document owns
  // its entry wrappers, and the native session history owns the cursor.
  const secret = Symbol();
  const entryData = new WeakMap(), destinationData = new WeakMap(), eventData = new WeakMap();
  const changes = new WeakMap(), transitions = new WeakMap(), activations = new WeakMap();
  const controllers = new WeakMap();
  const copy = globalThis.structuredClone.bind(globalThis);
  const later = globalThis.setTimeout.bind(globalThis);
  const deferred = Promise.withResolvers.bind(Promise);
  const typeNames = ["push","replace","reload","traverse"];
  const ids = new Uint8Array(16);
  function identifier() {
    crypto.getRandomValues(ids);
    ids[6] = (ids[6] & 15) | 64;
    ids[8] = (ids[8] & 63) | 128;
    const hex = ids.toHex();
    return hex.slice(0,8)+"-"+hex.slice(8,12)+"-"+hex.slice(12,16)+"-"+hex.slice(16,20)+"-"+hex.slice(20);
  }
  function error(name, message) { return new DOMException(message || name,name); }
  function illegal() { throw new TypeError("Illegal invocation"); }
  function data(map, value) { return map.get(value) || illegal(); }
  function requireNavigation(receiver) { if (receiver !== navigation) illegal(); }
  function active() { return host("active"); }
  function clone(value) { return value === undefined ? undefined : copy(value); }
  function option(value, allowed, fallback) {
    if (value === undefined) return fallback;
    if (typeof value === "symbol") throw new TypeError("Invalid enumeration");
    value = String(value);
    if (!allowed.includes(value)) throw new TypeError("Invalid enumeration");
    return value;
  }
  function dictionary(value) {
    if (value == null) return {};
    if (Object(value) !== value) throw new TypeError("Expected dictionary");
    return value;
  }
  function emit(target,event) { return host("emit",target,event); }
  function eventHandler(prototype,name) {
    const slots=new WeakMap();
    Object.defineProperty(prototype,"on"+name,{
      enumerable:true,configurable:true,
      get(){return slots.get(this)?.value ?? null},
      set(next){
        const slot=slots.get(this);
        if (typeof next !== "function") {
          if (slot) {this.removeEventListener(name,slot.listener); slots.delete(this)}
        } else if (slot) slot.value=next;
        else {
          const nextSlot={value:next,listener(e){if(nextSlot.value.call(this,e)===false)e.preventDefault()}};
          slots.set(this,nextSlot);
          this.addEventListener(name,nextSlot.listener);
        }
      }
    });
  }

  class NavigationHistoryEntry extends EventTarget {
    constructor(token,...args) {
      if (token!==secret) throw new TypeError("Illegal constructor");
      super();
      entryData.set(this,args[0]);
    }
    get key(){const d=data(entryData,this);return active()?d.key:""}
    get id(){const d=data(entryData,this);return active()?d.id:""}
    get url(){const d=data(entryData,this);return active()?d.url:null}
    get index(){data(entryData,this);return active()?entries.indexOf(this):-1}
    get sameDocument(){return data(entryData,this).local && active()}
    getState(){const d=data(entryData,this);return active()?clone(d.state):undefined}
  }
  eventHandler(NavigationHistoryEntry.prototype,"dispose");
  function makeEntry(url,state,key=identifier(),local=true) {
    return new NavigationHistoryEntry(secret,{url,key,id:identifier(),local,state});
  }

  class NavigationDestination {
    constructor(token,...args){if(token!==secret)throw new TypeError("Illegal constructor");destinationData.set(this,args[0])}
    get key(){return data(destinationData,this).key}
    get id(){return data(destinationData,this).id}
    get url(){return data(destinationData,this).url}
    get index(){const d=data(destinationData,this);return d.target?d.target.index:-1}
    get sameDocument(){return data(destinationData,this).sameDocument}
    getState(){return clone(data(destinationData,this).state)}
  }
  class NavigationTransition {
    constructor(token,...args){if(token!==secret)throw new TypeError("Illegal constructor");transitions.set(this,args[0])}
    get from(){return data(transitions,this).from}
    get to(){return data(transitions,this).event.destination}
    get navigationType(){return data(transitions,this).type}
    get committed(){return data(transitions,this).transitionCommit.promise}
    get finished(){return data(transitions,this).transitionEnd.promise}
  }
  class NavigationActivation {
    constructor(token,...args){if(token!==secret)throw new TypeError("Illegal constructor");activations.set(this,args[0])}
    get from(){return data(activations,this).from}
    get entry(){return data(activations,this).entry}
    get navigationType(){return data(activations,this).type}
  }
  class NavigationCurrentEntryChangeEvent extends Event {
    constructor(type,init) {
      super(type,init);
      init=dictionary(init);
      const from=init.from;
      if (!entryData.has(from)) throw new TypeError("Expected a NavigationHistoryEntry");
      changes.set(this,{from,type:init.navigationType == null ? null : option(init.navigationType,typeNames)});
    }
    get from(){return data(changes,this).from}
    get navigationType(){return data(changes,this).type}
  }
  function change(from,kind) {
    emit(navigation,new NavigationCurrentEntryChangeEvent("currententrychange",{navigationType:kind,from}));
  }
  function checkInterception(state) {
    if (!active()) throw error("InvalidStateError");
    if (!state.tx || !state.canIntercept) throw error("SecurityError");
    if (state.tx.event.defaultPrevented || state.tx.aborted) throw error("InvalidStateError");
    return state.tx;
  }
  class NavigateEvent extends Event {
    constructor(type,init) {
      super(type,init);
      init=dictionary(init);
      const {destination,signal}=init;
      if(!destinationData.has(destination) || !(signal instanceof AbortSignal))
        throw new TypeError("Invalid navigation destination or signal");
      if(init.formData!=null && !(init.formData instanceof FormData))throw new TypeError("Expected FormData");
      if(init.sourceElement!=null && !(init.sourceElement instanceof Element))throw new TypeError("Expected Element");
      eventData.set(this,{destination,signal,canIntercept:!!init.canIntercept,
        navigationType:option(init.navigationType,typeNames,"push"),hashChange:!!init.hashChange,
        info:init.info,formData:init.formData??null,userInitiated:!!init.userInitiated,
        downloadRequest:init.downloadRequest==null?null:String(init.downloadRequest),
        hasUAVisualTransition:!!init.hasUAVisualTransition,sourceElement:init.sourceElement??null});
    }
    intercept(options={}) {
      const state=data(eventData,this);
      const tx=checkInterception(state);
      if(!tx.dispatching)throw error("InvalidStateError");
      const opt=dictionary(options);
      const focus=option(opt.focusReset,["manual","after-transition"]);
      const handler=opt.handler, pre=opt.precommitHandler;
      const scroll=option(opt.scroll,["manual","after-transition"]);
      if(handler!==undefined && typeof handler!=="function")throw new TypeError("Invalid intercept handler");
      if(pre!==undefined && typeof pre!=="function")throw new TypeError("Invalid precommit handler");
      if(pre && !this.cancelable)throw error("InvalidStateError");
      tx.intercepted=true;
      if(handler)tx.handlers.push(handler);
      if(pre)tx.pre.push(pre);
      if(focus)tx.focus=focus;
      if(scroll)tx.scroll=scroll;
    }
    scroll(){
      const tx=checkInterception(data(eventData,this));
      if(!tx.intercepted || tx.phase!=="committed" || tx.scrolled) throw error("InvalidStateError");
      scrollNow(tx);
    }
  }
  for(const name of ["navigationType","destination","canIntercept","userInitiated","hashChange","signal",
                     "formData","downloadRequest","info","hasUAVisualTransition","sourceElement"]){
    const field={get [name](){return data(eventData,this)[name]}};
    Object.defineProperty(NavigateEvent.prototype,name,Object.getOwnPropertyDescriptor(field,name));
  }

  class NavigationPrecommitController {
    constructor(token,...args){if(token!==secret)throw new TypeError("Illegal constructor");controllers.set(this,args[0])}
    redirect(input,options={}) {
      const tx=data(controllers,this);
      if (tx.phase!=="precommit" || !active())throw error("InvalidStateError");
      if (tx.type==="traverse"||tx.type==="reload")throw error("InvalidStateError");
      const next=parseURL(input);
      if(!canRewrite(next))throw error("SecurityError");
      const opt=dictionary(options), history=option(opt.history,["auto","push","replace"],"auto");
      if(history!=="auto") tx.type=history;
      if("state" in opt) tx.dest.state=clone(opt.state);
      if("info" in opt)eventData.get(tx.event).info=opt.info;
      tx.dest.url=next.href;
      eventData.get(tx.event).navigationType=tx.type;
      tx.dest.sameDocument=true;
    }
    addHandler(handler) {
      const tx=data(controllers,this);
      if(typeof handler!=="function")throw new TypeError("Expected a function");
      if(tx.phase!=="precommit" || !active())throw error("InvalidStateError");
      tx.handlers.push(handler);
    }
  }

  function promises() {
    const commit=deferred(),finish=deferred();
    // Navigation failures are observed through navigateerror even if the
    // caller chooses to await just one of these promises.
    commit.promise.catch(()=>{});
    finish.promise.catch(()=>{});
    return {commit,finish,result:{committed:commit.promise,finished:finish.promise}};
  }
  function reject(request,reason) {
    request.commit.reject(reason);
    request.finish.reject(reason);
    return request.result;
  }
  function failRequest(reason){return reject(promises(),reason)}
  function parseURL(input){
    if(typeof input==="symbol")throw new TypeError("Expected a URL");
    const value=String(input);
    try{return new URL(value,document.baseURI)}
    catch{throw error("SyntaxError","Invalid navigation URL")}
  }
  function withoutHash(url){return url.split("#",1)[0]}
  function canRewrite(url) {
    const here=new URL(location.href);
    if (url.protocol!==here.protocol || url.host!==here.host ||
        url.username!==here.username || url.password!==here.password) return false;
    if(here.protocol==="http:"||here.protocol==="https:")return true;
    return withoutHash(here.href)===withoutHash(url.href);
  }
  function scrollNow(tx) {
    tx.scrolled=true;
    if(tx.type==="traverse"||tx.type==="reload")return;
    if(tx.dest.url.includes("#"))host("scroll");
    else window.scrollTo(0,0);
  }
  function abort(tx,reason=error("AbortError","Navigation was aborted")) {
    if(!tx || tx.aborted || tx.phase==="finished")return;
    tx.aborted=true;
    tx.phase="aborted";
    if(ongoing===tx)ongoing=null;
    tx.controller.abort(reason);
    dispatchError(tx,reason);
  }
  function dispatchError(tx,reason){
    if(ongoing===tx)ongoing=null;
    try {
      let message="Navigation failed";
      try{message=String(reason)}catch{}
      emit(navigation,new ErrorEvent("navigateerror",{error:reason,message,filename:tx.from.url,
        lineno:tx.site[0],colno:tx.site[1]}));
    } finally {
      reject(tx.request,reason);
      tx.transitionCommit?.reject(reason);
      tx.transitionEnd?.reject(reason);
      if(transition===tx.transition)transition=null;
      tx.phase="finished";
    }
  }
  function settle(tx){
    if(tx.aborted || tx.phase!=="committed")return;
    if(tx.intercepted){
      if(!tx.scrolled && tx.scroll!=="manual")scrollNow(tx);
      if(tx.focus!=="manual" && document.activeElement===tx.focusBefore && document.activeElement!==document.body){
        document.activeElement?.blur();
      }
    }
    if(ongoing===tx)ongoing=null;
    tx.phase="finished";
    emit(navigation,new Event("navigatesuccess"));
    if(transition===tx.transition)transition=null;
    tx.request.finish.resolve(tx.entry);
    tx.transitionEnd?.resolve();
  }
  function callbacks(tx,handlers,args){
    const promises=[];
    for(const handler of handlers){
      try{
        const value=handler(...args);
        if(value!==undefined)promises.push(Promise.resolve(value));
      }catch(e){promises.push(Promise.reject(e))}
    }
    return Promise.all(promises);
  }
  function committed(tx,kind,index,url) {
    if(tx.aborted)return;
    const discarded=[];
    if(kind==="traverse"){
      cursor=index;
    }else if(kind==="reload") {
      entryData.get(entries[cursor]).state=tx.dest.state;
    }else{
      const replace=kind==="replace";
      const next=makeEntry(url,tx.dest.state,replace?entries[cursor].key:undefined);
      if(replace){
        discarded.push(entries[cursor]);
        entries[cursor]=next;
      }else{
        discarded.push(...entries.splice(cursor+1));
        entries.push(next);
        cursor++;
      }
    }
    tx.phase="committed";
    tx.entry=entries[cursor];
    tx.request.commit.resolve(tx.entry);
    tx.transitionCommit?.resolve();
    change(tx.from,kind);
    for(const e of discarded) emit(e,new Event("dispose"));
    if(tx.aborted)return;
    const completed=callbacks(tx,tx.handlers,[]);
    completed.then(()=>settle(tx),reason=>{if(!tx.aborted)dispatchError(tx,reason)});
  }

  function commitHere(tx) {
    if(tx.aborted || ongoing!==tx)return;
    try{
      const old=location.href;
      if(tx.type!=="reload")host("write",tx.dest.url,tx.type==="replace");
      committed(tx,tx.type,cursor,location.href);
      if(!tx.aborted && tx.type!=="reload"){
        if(!tx.intercepted)scrollNow(tx);
        host("hash",old);
      }
    }catch(e){dispatchError(tx,e)}
  }
  function createTransition(tx) {
    tx.transitionCommit=deferred();
    tx.transitionEnd=deferred();
    tx.transitionCommit.promise.catch(()=>{});
    tx.transitionEnd.promise.catch(()=>{});
    tx.transition=new NavigationTransition(secret,tx);
    transition=tx.transition;
  }
  function begin(url,type,source,options,request,target,element=null,download=null){
    if(ongoing)abort(ongoing);
    const from=entries[cursor];
    const sameURL=withoutHash(url.href)===withoutHash(location.href);
    const hashChange=source!=="history" && type!=="reload" && sameURL && url.href!==location.href;
    const sameDocument=source==="history"||source==="traverse"||
      (type!=="reload" && sameURL && url.href.includes("#"));
    const controller=new AbortController();
    const dest={url:url.href,sameDocument,target,key:target?.key??"",
      id:target?.id??"",state:options.state};
    const tx={type,source,controller,dest,request,from,site:host("site"),phase:"dispatch",handlers:[],pre:[],
      dispatching:true,focusBefore:document.activeElement,intercepted:false,aborted:false,scrolled:false};
    tx.event=new NavigateEvent("navigate",{navigationType:type,cancelable:true,signal:controller.signal,
      info:options.info,destination:new NavigationDestination(secret,dest),hashChange,
      userInitiated:false,canIntercept:canRewrite(url),sourceElement:element,downloadRequest:download});
    eventData.get(tx.event).tx=tx;
    ongoing=tx;
    try{emit(navigation,tx.event)}
    finally{tx.dispatching=false}
    if(tx.aborted||ongoing!==tx)return true;
    if(tx.event.defaultPrevented){abort(tx);return true}
    if(tx.intercepted){
      createTransition(tx);
      if(tx.pre.length){
        tx.phase="precommit";
        const control=new NavigationPrecommitController(secret,tx);
        callbacks(tx,tx.pre,[control]).then(()=>{
          if(tx.aborted||ongoing!==tx)return;
          if (tx.type==="traverse") {
            const index=tx.dest.target?.index??-1;
            if(index<0){abort(tx);return}
            resuming=tx;
            try{host("move",index-cursor)}finally{resuming=null}
          } else commitHere(tx);
        },reason=>{if(!tx.aborted)dispatchError(tx,reason)});
        return true;
      }
    }
    if(source==="history" || source==="traverse")return false;
    if(tx.intercepted || (sameDocument && source==="api")){
      commitHere(tx);return true;
    }
    if(source==="api"){
      // Let the embedder perform the actual cross-document load. Nothing
      // in this realm is committed merely by requesting it.
      bypass=true;
      try{
        if(type==="reload")location.reload();
        else if(type==="replace")location.replace(url.href);
        else location.assign(url.href);
      }finally{bypass=false}
      return true;
    }
    return false;
  }

  function run(input,options,reload) {
    const opts=dictionary(options);
    const info=opts.info;
    const behavior=reload?"replace":option(opts.history,["auto","push","replace"],"auto");
    const supplied=opts.state;
    const request=promises();
    if(!active() || disabled)return reject(request,error("InvalidStateError"));
    try {
      const url=reload?new URL(location.href):parseURL(input);
      if (url.protocol==="javascript:" && behavior==="push")return reject(request,error("NotSupportedError"));
      const kind=reload?"reload":behavior==="auto"?(url.href===location.href?"replace":"push"):behavior;
      const state=reload && supplied===undefined?entryData.get(entries[cursor]).state:clone(supplied);
      begin(url,kind,"api",{info,state},request,null);
    }catch(e){reject(request,e)}
    return request.result;
  }

  function traverse(index,options){
    const info=dictionary(options).info;
    if(!active() || disabled || !entries[index])return failRequest(error("InvalidStateError"));
    const target=entries[index];
    if(index===cursor)return {committed:Promise.resolve(target),finished:Promise.resolve(target)};
    const older=pending.get(target.key);
    if(older)return older.request.result;
    const request=promises();
    const work={request,target,info};
    pending.set(target.key,work);
    later(()=>{
      pending.delete(target.key);
      if(target.index<0||!active()){reject(request,error("InvalidStateError"));return}
      if(target.index===cursor){request.commit.resolve(target);request.finish.resolve(target);return}
      traversing=work;
      try{host("move",target.index-cursor)}
      catch(e){reject(request,e)}
      finally{traversing=null}
    },0);
    return request.result;
  }

  class Navigation extends EventTarget {
    constructor(token){if(token!==secret)throw new TypeError("Illegal constructor");super()}
    entries(){requireNavigation(this);return disabled||!active()?[]:entries.slice()}
    get currentEntry(){requireNavigation(this);return disabled||!active()?null:entries[cursor]}
    get activation(){requireNavigation(this);return disabled||!active()?null:activation}
    get transition(){requireNavigation(this);return transition}
    get canGoBack(){requireNavigation(this);return !disabled && active() && cursor>0}
    get canGoForward(){requireNavigation(this);return !disabled && active() && cursor+1<entries.length}
    updateCurrentEntry(options){
      requireNavigation(this);
      const state=dictionary(options).state;
      if(state===undefined)throw new TypeError("Missing state");
      const current=this.currentEntry;
      if(!current)throw error("InvalidStateError");
      entryData.get(current).state=clone(state);
      change(current,null);
    }
    navigate(url,options={}) {
      requireNavigation(this);
      if(arguments.length===0 || typeof url==="symbol")throw new TypeError("Expected a URL");
      return run(String(url),options,false);
    }
    reload(options={}){requireNavigation(this);return run(null,options,true)}
    back(options={}){requireNavigation(this);return traverse(cursor-1,options)}
    forward(options={}){requireNavigation(this);return traverse(cursor+1,options)}
    traverseTo(key,options={}){
      requireNavigation(this);
      if(!arguments.length || typeof key==="symbol")throw new TypeError("Missing entry key");
      const name=String(key);
      return traverse(entries.findIndex(entry=>entry.key===name),options);
    }
  }
  for(const name of ["navigate","navigatesuccess","navigateerror","currententrychange"])eventHandler(Navigation.prototype,name);
  const constructors={Navigation,NavigationHistoryEntry,NavigationDestination,NavigationTransition,
    NavigationActivation,NavigateEvent,NavigationCurrentEntryChangeEvent,NavigationPrecommitController};
  for (const [name,Ctor] of Object.entries(constructors)){
    for (const property of Object.getOwnPropertyNames(Ctor.prototype)){
      if(property!=="constructor")Object.defineProperty(Ctor.prototype,property,{enumerable:true});
    }
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:name,configurable:true});
    if(Ctor!==NavigateEvent && Ctor!==NavigationCurrentEntryChangeEvent)
      Object.defineProperty(Ctor,"length",{value:0});
  }

  const navigation=new Navigation(secret);
  const [initial,urls,source,initialType]=host("snapshot");
  const entries=urls.map(url=>makeEntry(url,undefined));
  let cursor=initial,transition=null,ongoing=null,traversing=null,resuming=null,bypass=false;
  const disabled=location.protocol==="data:";
  const prior=source?makeEntry(source,undefined,undefined,false):null;
  const activation=new NavigationActivation(secret,{from:prior,entry:entries[cursor],type:initialType});
  const pending=new Map();

  function historyBefore(url,type,source,index,element,download){
    if(disabled || bypass || !active())return false;
    if(resuming && source==="traverse" && resuming.dest.target===entries[index])return false;
    const target=source==="traverse"?entries[index]:null;
    const carry=source==="location" && (type==="reload" ||
      (url.includes("#") && withoutHash(url)===withoutHash(location.href)));
    const options={info:traversing?.info,state:target?entryData.get(target).state:
      carry?entryData.get(entries[cursor]).state:undefined};
    return begin(new URL(url),type,source,options,traversing?.request??promises(),target,element,download);
  }
  function historyAfter(kind,index,url){
    if(!ongoing || disabled || bypass)return;
    committed(ongoing,kind,index,url);
  }
  function historyStop(){if(ongoing)abort(ongoing)}
  return {...constructors,navigation,historyBefore,historyAfter,historyStop};
}
