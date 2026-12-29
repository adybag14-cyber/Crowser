// The Rust catalog owns committed data and grants one transaction at a time.
// Each realm owns only its local connection, request and cursor wrappers.
((host, stringList, state) => {
  "use strict";
  const secret = {};
  const error = (name, message = name) => new DOMException(message, name);
  const fail = (name, message) => { throw error(name, message); };
  const required = (args, n = 1) => {
    if (args.length < n) throw new TypeError("Missing required argument");
  };
  function string(value) {
    if (typeof value === "symbol") throw new TypeError("Cannot convert a symbol to a string");
    return String(value);
  }
  function init(obj, token, data) {
    if (token !== secret) throw new TypeError("Illegal constructor");
    state.set(obj, data);
  }
  function info(obj) {
    const data = state.get(obj);
    if (!data) throw new TypeError("Illegal invocation");
    return data;
  }
  const clone = value => host("clone", value);
  const key = value => host("key", value);
  const copyKey = value => key(value)[1];
  const names = entries => stringList({}, entries.slice().sort());
  const task = fn => host("task",fn);
  const cmp = (a,b) => a < b ? -1 : a > b ? 1 : 0;
  const validDirection = value => {
    const mode = value === undefined ? "next" : string(value);
    if (!["next","nextunique","prev","prevunique"].includes(mode))
      throw new TypeError("Invalid cursor direction");
    return mode;
  };
  function unsigned(value, upper = 4294967295) {
    const n = Math.trunc(+value);
    if (!Number.isFinite(n) || n<0 || n>upper) throw new TypeError("Out of range");
    return n;
  }
  function handlers(C, types) {
    for (const type of types) {
      const values = new WeakMap();
      Object.defineProperty(C.prototype,"on"+type,{
        enumerable:true, configurable:true,
        get() { return values.get(this)?.callback ?? null; },
        set(callback) {
          let saved = values.get(this);
          if (typeof callback !== "function") {
            if (saved) this.removeEventListener(type,saved.listener);
            values.delete(this);
          } else if (saved) saved.callback = callback;
          else {
            saved = {callback,listener:e=>{
              if(saved.callback.call(this,e)===false)e.preventDefault();
            }};
            values.set(this,saved);
            this.addEventListener(type,saved.listener);
          }
        },
      });
    }
  }

  class IDBKeyRange {
    constructor(token, lo, hi, lowerOpen, upperOpen) {
      init(this,token,{lo,hi,lowerOpen,upperOpen});
    }
    get lower() {return info(this).lo?.[1];}
    get upper() {return info(this).hi?.[1];}
    get lowerOpen() {return info(this).lowerOpen;}
    get upperOpen() {return info(this).upperOpen;}
    includes(value) {required(arguments);return inside(info(this),key(value)[0]);}
    static only(value) {
      required(arguments);
      const k=key(value);
      return new IDBKeyRange(secret,k,k,false,false);
    }
    static lowerBound(value, open=false) {
      required(arguments);
      return new IDBKeyRange(secret,key(value),null,!!open,true);
    }
    static upperBound(value, open=false) {
      required(arguments);
      return new IDBKeyRange(secret,null,key(value),true,!!open);
    }
    static bound(lower,upper,lowerOpen=false,upperOpen=false) {
      required(arguments,2);
      const a=key(lower), b=key(upper);
      if (a[0]>b[0] || (a[0]===b[0] && (lowerOpen || upperOpen))) fail("DataError");
      return new IDBKeyRange(secret,a,b,!!lowerOpen,!!upperOpen);
    }
  }
  function range(value, optional=true) {
    if (optional && (value===null || value===undefined)) return null;
    return info(value instanceof IDBKeyRange ? value : IDBKeyRange.only(value));
  }
  function inside(bounds, token) {
    if (!bounds) return true;
    const {lo,hi,lowerOpen,upperOpen}=bounds;
    return (!lo || (lowerOpen ? token>lo[0] : token>=lo[0])) &&
           (!hi || (upperOpen ? token<hi[0] : token<=hi[0]));
  }

  class IDBVersionChangeEvent extends Event {
    constructor(type, options={}) {
      required(arguments);
      super(type,options);
      init(this,secret,{oldVersion:Number(options?.oldVersion??0),
        newVersion:options?.newVersion==null?null:Number(options.newVersion)});
    }
    get oldVersion(){return info(this).oldVersion;}
    get newVersion(){return info(this).newVersion;}
  }
  const versionEvent=(type,oldVersion,newVersion)=>new IDBVersionChangeEvent(type,{oldVersion,newVersion});

  // Only requests exported to another document have a native observer.
  // Keep its one status bit in step with subsequent cursor iterations.
  function ready(data, value) {
    data.readyState=value;
    if (data.readiness) host("ready",data.readiness,value==="done");
  }
  class IDBRequest extends EventTarget {
    constructor(token,source,transaction) {
      super();
      init(this,token,{source,transaction,readyState:"pending",readiness:null,result:undefined,error:null});
    }
    get result() {
      const d=info(this);
      if(d.readyState!=="done")fail("InvalidStateError");
      return d.result;
    }
    get error() {
      const d=info(this);
      if(d.readyState!=="done")fail("InvalidStateError");
      return d.error;
    }
    get source(){return info(this).source;}
    get transaction(){return info(this).transaction;}
    get readyState(){return info(this).readyState;}
  }
  handlers(IDBRequest,["success","error"]);
  class IDBOpenDBRequest extends IDBRequest {}
  handlers(IDBOpenDBRequest,["blocked","upgradeneeded"]);

  function finishRequest(request,result,reason=null) {
    const s=info(request);
    s.result=result;
    s.error=reason;
    ready(s,"done");
    const event=reason?new Event("error",{bubbles:true,cancelable:true}):new Event("success");
    const tx=s.transaction;
    if(!tx){
      host("emit",request,event);
      if(s.ticket)host("retire",s.name,s.ticket);
      return;
    }
    const t=info(tx);
    t.turn=host("turn");
    let flags;
    t.dispatching=true;
    try{flags=host("emit",request,event,tx,t.db);}
    finally{t.dispatching=false;}
    if(t.done)return;
    if((flags&2) && !t.closing)cancel(tx,error("AbortError","Listener threw"));
    else if(reason && (flags&1))cancel(tx,reason);
  }

  function checkPath(path) {
    const parse = p => {
      const name=string(p);
      if (name!=="" && !name.split(".").every(s=>/^[$_\p{ID_Start}][$\u200c\u200d\p{ID_Continue}]*$/u.test(s)))
        fail("SyntaxError","Invalid key path");
      return name;
    };
    if (Array.isArray(path)) {
      if (!path.length) fail("SyntaxError");
      return path.map(parse);
    }
    return parse(path);
  }
  const missing={};
  function extract(value,path) {
    if (Array.isArray(path)) {
      const keys=path.map(p=>extract(value,p));
      return keys.includes(missing)?missing:keys;
    }
    if (path==="") return value;
    for(const part of path.split(".")) {
      if (value==null) return missing;
      if(!Object.hasOwn(value,part) &&
          !(typeof Blob==="function" && value instanceof Blob &&
            ["size","type","name","lastModified","lastModifiedDate"].includes(part) && part in value)) return missing;
      value=value[part];
    }
    return value;
  }
  function inject(value,path,generated) {
    const parts=path.split(".");
    for(let i=0;i<parts.length;i++) {
      if(value===null || typeof value!=="object") fail("DataError");
      const name=parts[i];
      if(!Object.hasOwn(value,name)) {
        const last = i===parts.length-1;
        if(generated===undefined) return;
        Object.defineProperty(value,name,{
          value:last?generated:{}, enumerable:true,writable:true,configurable:true
        });
      }
      value=value[name];
    }
  }

  // The schema is copied into each connection. Only a transaction with a
  // live catalog lease reads or mutates the associated record image.
  const inactive = t => t.closing || (!t.dispatching && t.turn!==host("turn"));
  const notActive = tx => {
    const t=info(tx);
    if(t.done || inactive(t))fail("TransactionInactiveError");
    return t;
  };
  function writable(t) {
    if(t.mode==="readonly")fail("ReadOnlyError");
  }
  function upgrade(t) {
    if(t.mode!=="versionchange")fail("InvalidStateError");
    if(t.done || inactive(t))fail("TransactionInactiveError");
  }
  function schema(stores) {
    return stores.map(s=>({name:s.name,path:s.path,auto:s.auto,indexes:s.indexes.map(i=>({...i}))}));
  }
  function current(db) {
    const d=info(db);
    if(d.upgrading && !info(d.upgrading).done)return info(d.upgrading).stores;
    return d.schema;
  }
  // The catalog keeps immutable packets. The sorted key directory is
  // sufficient to count, seek or remove records. Materialize full clones
  // only for keys and values the transaction actually reads.
  function loadStores(stores,tokens) {
    let slot=0;
    for(const store of stores){
      store.rows=Array.from({length:store.count},()=>{
        const id=slot++;
        return {slot:id,token:tokens[id],loaded:false,primary:undefined,value:undefined};
      });
    }
    return stores;
  }
  function materialize(t,row) {
    if(!row.loaded) {
      const pair=host("record",info(t.db).name,t.ticket,row.slot);
      row.primary=pair[0];
      row.value=pair[1];
      row.loaded=true;
    }
    return row;
  }
  function release(tx,commit) {
    const t=info(tx), d=info(t.db);
    if(!t.ticket){
      if(t.pending){
        host("finish",d.name,t.pending,false);
        t.pending=0;
      }
      return;
    }
    const listener = commit && t.open ? d.change : undefined;
    try {
      let images,values;
      if(commit && t.mode!=="readonly"){
        values=[];
        images=t.stores.map(store=>{
          for(const r of store.rows)values.push(r.slot>=0?r.slot:[r.token,[r.primary,r.value]]);
          return {name:store.name,path:store.path,auto:store.auto,next:store.next,
            indexes:store.indexes,count:store.rows.length};
        });
      }
      host("finish",d.name,t.ticket,commit,images,listener,values);
    }
    catch (e) {
      // A failed clone can leave the lease open. Releasing an already
      // rejected write is harmless.
      try{host("finish",d.name,t.ticket,false);}catch{}
      throw e;
    } finally { t.ticket=0; }
  }
  function detach(db) {
    const d=info(db);
    if (d.closed && d.tasks===0 && d.id) {
      host("close",d.name,d.id);
      d.id=0;
    }
  }
  function complete(tx) {
    const t=info(tx),d=info(t.db);
    if(t.done)return;
    try{ release(tx,true); }catch(reason){cancel(tx,reason);return;}
    t.done=true;
    if(t.open) {
      t.undo=null;
      d.schema=schema(t.stores);
      d.upgrading=null;
    }
    t.stores=null;
    t.views=null;t.created=null;
    d.tasks--;
    detach(t.db);
    if(t.open)task(()=>{
      if(d.closed)finishRequest(t.open,undefined,error("AbortError"));
      else finishRequest(t.open,t.db);
    });
    host("emit",tx,new Event("complete"),t.db);
    if(t.open)info(t.open).transaction=null;
  }
  function cancel(tx, reason) {
    const t=info(tx), d=info(t.db);
    if(t.done)return;
    t.done=true;t.error=reason;
    release(tx,false);
    const remaining=t.queue.splice(0);
    if(t.open) {
      // Restore metadata on every already-exposed wrapper synchronously.
      for(const undo of t.undo.reverse())undo();
      t.undo=null;
      t.scope=d.schema.map(s=>s.name);
      d.version=t.previous;
      d.closed=true;
      d.id=0;
    }
    t.stores=null;
    t.views=null;t.created=null;
    d.tasks--;
    detach(t.db);
    task(()=>{
      for(const {request} of remaining)if(request)finishRequest(request,undefined,error("AbortError"));
      if(t.open)d.upgrading=null;
      host("emit",tx,new Event("abort",{bubbles:true}),t.db);
      if(t.open){
        info(t.open).transaction=null;
        task(()=>finishRequest(t.open,undefined,error("AbortError")));
      }
    });
  }

  function execute(tx) {
    const t=info(tx),d=info(t.db);
    if(t.done)return;
    if(!t.ticket){
      try{
        const lock=host(t.mode==="readonly"?"read":"write",d.name,0,t.pending,false);
        if(lock[0]==="busy"){
          setTimeout(()=>execute(tx),2);
          return;
        }
        t.ticket=lock[1];
        t.pending=0;
        t.stores=loadStores(lock[4],lock[5]);
      }catch(e){
        // The host releases a granted lease if deserialization fails.
        if(t.pending)try{host("finish",d.name,t.pending,false);}catch{}
        t.pending=0;
        cancel(tx,e);
        return;
      }
    }
    if(t.queue.length===0){complete(tx);return;}
    const {request,work}=t.queue.shift();
    try {
      const result=work(t);
      if(request)finishRequest(request,result);
    }catch(reason) {
      if(request)finishRequest(request,undefined,reason);
      else cancel(tx,reason);
    }
    if(!t.done){
      // Listener jobs have drained. Once there are no more requests, the
      // commit has started even if a timer runs before the completion task.
      if(!t.queue.length)t.closing=true;
      task(()=>execute(tx));
    }
  }
  function enqueue(source,tx,work,existing) {
    const t=notActive(tx);
    const request=existing ?? new IDBRequest(secret,source,tx);
    ready(info(request),"pending");
    t.queue.push({request,work});
    return request;
  }

  class IDBTransaction extends EventTarget {
    constructor(token,db,mode,scope,durability,ticket=0,stores=null,open=null,previous=0){
      super();
      init(this,token,{db,mode,scope,durability,ticket,stores,open,previous,queue:[],
        turn:host("turn"),revision:0,views:null,undo:open?[]:null,created:open?new WeakSet():null,
        closing:false,done:false,error:null,handles:new Map()});
      info(db).tasks++;
    }
    get db(){return info(this).db;}
    get mode(){return info(this).mode;}
    get durability(){return info(this).durability;}
    get error(){return info(this).error;}
    get objectStoreNames(){return names(info(this).scope);}
    objectStore(name) {
      required(arguments);
      const t=info(this);
      if(t.done)fail("InvalidStateError");
      name=string(name);
      if(!t.scope.includes(name))fail("NotFoundError");
      if(!t.handles.has(name)){
        const spec=current(t.db).find(s=>s.name===name);
        if(!spec)fail("NotFoundError");
        t.handles.set(name,new IDBObjectStore(secret,this,spec));
      }
      return t.handles.get(name);
    }
    abort(){
      const t=info(this);
      if (t.done || t.closing) fail("InvalidStateError");
      cancel(this,null);
    }
    commit(){
      const t=info(this);
      if(t.done || inactive(t))fail("InvalidStateError");
      t.closing=true;
    }
  }
  handlers(IDBTransaction,["abort","complete","error"]);

  class IDBDatabase extends EventTarget {
    constructor(token,name,id,version,stores) {
      super();
      const data={name,id,version,schema:schema(stores),closed:false,tasks:0,upgrading:null};
      init(this,token,data);
      data.change=(from,to)=>{
        if(!data.closed)this.dispatchEvent(versionEvent("versionchange",from,to));
      };
    }
    get name(){return info(this).name;}
    get version(){return info(this).version;}
    get objectStoreNames(){return names(current(this).map(s=>s.name));}
    close(){
      const d=info(this);
      d.closed=true;
      detach(this);
    }
    createObjectStore(name,options={}) {
      required(arguments);
      const tx=info(this).upgrading;
      if(!tx)fail("InvalidStateError");
      const t=info(tx);upgrade(t);
      name=string(name);
      const raw=options?.keyPath;
      const path=raw==null?null:checkPath(raw);
      const auto=!!options?.autoIncrement;
      if(t.scope.includes(name))fail("ConstraintError");
      if(auto && (path==="" || Array.isArray(path))) fail("InvalidAccessError");
      t.stores.push({name,path,auto,next:1,indexes:[],rows:[]});
      t.scope.push(name);
      const handle=tx.objectStore(name);
      t.created.add(info(handle).spec);
      t.undo.push(()=>{info(handle).deleted=true;});
      return handle;
    }
    deleteObjectStore(name) {
      required(arguments);
      const tx=info(this).upgrading;
      if(!tx)fail("InvalidStateError");
      const t=info(tx);upgrade(t);
      name=string(name);
      const i=t.stores.findIndex(s=>s.name===name);
      if(i<0)fail("NotFoundError");
      t.stores.splice(i,1);
      t.scope.splice(t.scope.indexOf(name),1);
      if(t.handles.has(name)){
        const handle=info(t.handles.get(name));
        handle.deleted=true;
        t.undo.push(()=>{handle.deleted=false;});
      }
      t.handles.delete(name);
    }
    transaction(storeNames,mode="readonly",options={}) {
      required(arguments);
      const d=info(this);
      if(d.closed || d.upgrading)fail("InvalidStateError");
      mode=string(mode);
      if(!["readwrite","readonly","versionchange"].includes(mode))throw new TypeError("Invalid transaction mode");
      const durability=options?.durability===undefined?"default":string(options.durability);
      if(!["default","strict","relaxed"].includes(durability))throw new TypeError("Invalid durability");
      const scope=Array.from(new Set(typeof storeNames==="string" ? [storeNames] :
        storeNames!=null && typeof storeNames[Symbol.iterator]==="function" ?
        Array.from(storeNames,string):[string(storeNames)]));
      if(!scope.length)fail("InvalidAccessError");
      if(scope.some(name=>!d.schema.some(s=>s.name===name)))fail("NotFoundError");
      if(mode==="versionchange")throw new TypeError("Cannot start a versionchange transaction");
      const pending=host("reserve",d.name,d.id,mode==="readwrite",scope);
      const tx=new IDBTransaction(secret,this,mode,scope,durability);
      info(tx).pending=pending;
      task(()=>execute(tx));
      return tx;
    }
  }
  handlers(IDBDatabase,["versionchange","abort","error","close"]);

  function openDatabase(name,version,deleting) {
    const ticket=host("enqueue",name);
    const req=new IDBOpenDBRequest(secret,null,null);
    info(req).ticket=ticket;
    info(req).name=name;
    let blocked=false, notified=false;
    function poll() {
      let lock;
      try{lock=host(deleting?"delete":"open",name,version,info(req).ticket,!notified);}
      catch(reason){finishRequest(req,undefined,reason);return;}
      if(lock[0]!=="ready"){
        if(lock[0]==="blocked"){
          if(notified && !blocked){
            blocked=true;
            req.dispatchEvent(versionEvent("blocked",lock[1],deleting?null:version));
          }
          if(!notified){
            notified=true;
            task(poll);
            return;
          }
        }
        setTimeout(poll,2);
        return;
      }
      const [,ticket,oldVersion,nextVersion,stores]=lock;
      if(deleting){
        host("finish",name,ticket,true);
        const s=info(req);
        ready(s,"done");
        req.dispatchEvent(versionEvent("success",oldVersion,null));
        host("retire",name,s.ticket);
        return;
      }
      const db=new IDBDatabase(secret,name,ticket,nextVersion,stores);
      if(nextVersion!==oldVersion) {
        loadStores(stores,lock[5]);
        const tx=new IDBTransaction(secret,db,"versionchange",stores.map(s=>s.name),"default",
          ticket,stores,req,oldVersion);
        info(db).upgrading=tx;
        const r=info(req);
        r.transaction=tx;ready(r,"done");r.result=db;
        let flags;
        const t=info(tx);
        t.dispatching=true;
        try{flags=host("emit",req,versionEvent("upgradeneeded",oldVersion,nextVersion));}
        finally{t.dispatching=false;}
        if((flags&2) && !info(tx).closing)cancel(tx,error("AbortError"));
        if(!info(tx).done)task(()=>execute(tx));
      }else{
        host("finish",name,ticket,true,undefined,info(db).change);
        finishRequest(req,db);
      }
    }
    task(poll);
    return req;
  }

  class IDBFactory {
    constructor(token){init(this,token,{});}
    open(name,version=undefined) {
      info(this);required(arguments);
      name=string(name);
      if(version!==undefined){
        version=unsigned(version,Number.MAX_SAFE_INTEGER);
        if(!version)throw new TypeError("Invalid database version");
      }
      return openDatabase(name,version??0,false);
    }
    deleteDatabase(name){
      info(this);required(arguments);
      return openDatabase(string(name),0,true);
    }
    cmp(a,b){info(this);required(arguments,2);return cmp(key(a)[0],key(b)[0]);}
    async databases(){info(this);return host("list");}
  }

  function receiver(source) {
    const s=info(source);
    const owner=s.store || source;
    const store=info(owner);
    if(s.deleted || store.deleted)fail("InvalidStateError");
    const tx=store.tx;
    const t=notActive(tx);
    return {s,owner,store,tx,t};
  }
  function live(handle,tx) {
    // A queued operation on a store later deleted during this upgrade still
    // completes against its original image, even after name reuse.
    if(tx.mode==="versionchange")return handle.spec;
    const store=tx.stores.find(v=>v.name===handle.spec.name);
    if(!store)fail("InvalidStateError");
    return store;
  }
  // Records are kept in primary-key order, with binary lookup for direct
  // get/put. Keys and bytes are detached from the author's objects.
  function find(rows,token) {
    let lo=0, hi=rows.length;
    while(lo<hi) {
      const mid=(lo+hi)>>>1;
      if(rows[mid].token<token)lo=mid+1;else hi=mid;
    }
    return lo;
  }
  function indexKeys(spec,value) {
    const raw=extract(value,spec.path);
    if(raw===missing)return [];
    const parts=spec.multi && Array.isArray(raw)?raw:[raw], results=[], seen=new Set();
    for(const item of parts) {
      let k;
      try { k=key(item); }
      catch(e) { if(e?.name==="DataError")continue;throw e; }
      if(!seen.has(k[0])){seen.add(k[0]);results.push(k);}
    }
    return results;
  }
  function unique(t,spec, rows, adding, except) {
    if (!spec.unique) return;
    const seen=new Set();
    if (adding) for(const [tok] of indexKeys(spec,adding.value))seen.add(tok);
    for (const row of rows) {
      if (row.token===except) continue;
      for(const [tok] of indexKeys(spec,materialize(t,row).value)){
        if(seen.has(tok))fail("ConstraintError","Duplicate index key");
        if(!adding)seen.add(tok);
      }
    }
  }
  function write(handle,value,provided,add,cursor) {
    const {store,tx,t}=receiver(handle);
    writable(t);
    const spec=store.spec;
    if (spec.path!==null && provided!==undefined)fail("DataError");
    if (spec.path===null && provided===undefined && !spec.auto)fail("DataError");
    let pair=provided===undefined?null:key(provided);
    let copy;
    t.closing=true;
    try { copy=clone(value); }
    finally { t.closing=false; }
    if (spec.path!==null) {
      const raw=extract(copy,spec.path);
      if (raw!==missing)pair=key(raw);
      else {
        if(!spec.auto || cursor)fail("DataError");
        inject(copy,spec.path,undefined);
      }
    }
    if (cursor && pair?.[0]!==info(cursor).primaryToken)fail("DataError");
    // Schema edits take effect immediately for new requests. Previously
    // queued writes must observe the indexes that existed when submitted.
    const indexes=t.open?spec.indexes.slice():null;
    return enqueue(cursor||handle,tx,active=>{
      const table=live(store,active);
      let next=table.next;
      if (!pair) {
        if (next>2**53)fail("ConstraintError","Key generator exhausted");
        pair=key(next);
        if (spec.path!==null)inject(copy,spec.path,next);
      }
      const [token,primary]=pair;
      const pos=find(table.rows,token);
      const exists=table.rows[pos]?.token===token;
      if(add && exists)fail("ConstraintError","Duplicate primary key");
      const row={token,primary,value:copy,slot:-1,loaded:true};
      for(const index of (indexes??table.indexes))unique(active,index,table.rows,row,token);
      if (table.auto && typeof primary==="number" && primary>=next) {
        next=primary>=2**53?Infinity:Math.floor(primary)+1;
      }
      if(exists)table.rows[pos]=row;
      else table.rows.splice(pos,0,row);
      table.next=next;
      active.revision++;
      return copyKey(primary);
    });
  }

  class IDBRecord {
    constructor(token,entry) {
      if(token!==secret)throw new TypeError("Illegal constructor");
      init(this,token,{key:copyKey(entry.key??entry.row.primary),primary:copyKey(entry.row.primary),value:clone(entry.row.value)});
    }
    get key(){return info(this).key;}
    get primaryKey(){return info(this).primary;}
    get value(){return info(this).value;}
  }

  // Build an ordered secondary index once per mutation revision. Keep
  // the records private. Every result still gets separate keys and values.
  function ordered(t,store,idx) {
    const views=t.views??=new Map();
    const cached=views.get(idx);
    if(cached && cached.revision===t.revision)return cached.rows;
    const rows=[];
    for(const row of store.rows){
      for(const [token,k] of indexKeys(idx,materialize(t,row).value))rows.push({token,key:k,row});
    }
    rows.sort((a,b)=>cmp(a.token,b.token)||cmp(a.row.token,b.row.token));
    views.set(idx,{revision:t.revision,rows});
    return rows;
  }
  function view(t,store,idx,bounds,direction,limit=0) {
    const entries=[];
    if (!idx) {
      const begin=bounds?.lo?find(store.rows,bounds.lo[0]):0;
      for (let i=begin;i<store.rows.length;i++){
        const row=store.rows[i];
        if(bounds?.hi && row.token>bounds.hi[0])break;
        if (inside(bounds,row.token))entries.push({token:row.token,key:undefined,row});
        if(limit && entries.length===limit && !direction.startsWith("prev"))break;
      }
    } else {
      const sorted=ordered(t,store,idx);
      const begin=bounds?.lo?find(sorted,bounds.lo[0]):0;
      for(let i=begin;i<sorted.length;i++){
        const entry=sorted[i];
        if(bounds?.hi && entry.token>bounds.hi[0])break;
        if(inside(bounds,entry.token))entries.push(entry);
        if(limit && entries.length===limit && direction==="next")break;
      }
    }
    let rows=entries;
    if(direction.endsWith("unique"))rows=rows.filter((entry,i)=>!i||entry.token!==entries[i-1].token);
    if(direction.startsWith("prev"))rows.reverse();
    return rows;
  }
  function read(source,query,kind,count,direction) {
    const {s,store,tx}=receiver(source);
    const single=kind==="get" || kind==="key";
    if(kind==="records" || ((kind==="keys"||kind==="all") && query!==null &&
        typeof query==="object" && !Array.isArray(query) && !(query instanceof Date) &&
        !(query instanceof ArrayBuffer) && !ArrayBuffer.isView(query) && !(query instanceof IDBKeyRange))) {
      if(query!=null && typeof query!=="object" && typeof query!=="function")
        throw new TypeError("Expected a dictionary");
      count=query?.count;
      direction=validDirection(query?.direction);
      query=query?.query;
    }
    const bounds=range(query,!single);
    count=count===undefined?0:unsigned(count);
    return enqueue(source,tx,t=>{
      const table=live(store,t);
      if(kind==="count" && !s.store && !bounds)return table.rows.length;
      const entries=view(t,table,s.store?s.spec:null,bounds,direction||"next",single?1:count);
      if (kind==="count")return entries.length;
      if (single) {
        const first=entries[0];
        if(!first)return undefined;
        const row=materialize(t,first.row);
        return kind==="key"?copyKey(row.primary):clone(row.value);
      }
      if(count>0)entries.length=Math.min(count,entries.length);
      for(const entry of entries)materialize(t,entry.row);
      if(kind==="keys")return entries.map(r=>copyKey(r.row.primary));
      if(kind==="records")return entries.map(entry=>new IDBRecord(secret,entry));
      return entries.map(r=>clone(r.row.value));
    });
  }

  function rename(source,value) {
    const s=info(source);
    const store=s.store?info(s.store):s;
    const t=info(store.tx);
    if(s.deleted || store.deleted)fail("InvalidStateError");
    upgrade(t);
    value=string(value);
    const old=s.spec.name;
    if(old===value)return;
    const others=s.store?store.spec.indexes:t.stores;
    if(others.some(x=>x.name===value))fail("ConstraintError");
    const cache=s.store?store.handles:t.handles;
    cache.delete(old);cache.set(value,source);
    if(!s.store)t.scope[t.scope.indexOf(old)]=value;
    // Newly created objects become deleted handles on rollback. Their
    // last visible names survive even though they leave the schema.
    if(!t.created.has(s.spec))t.undo.push(()=>{s.spec.name=old;});
    s.spec.name=value;
  }
  class IDBObjectStore{
    constructor(token,tx,spec){
      init(this,token,{tx,spec,handles:new Map(),path:Array.isArray(spec.path)?spec.path.slice():spec.path});
    }
    get name(){return info(this).spec.name;}
    set name(v){rename(this,v);}
    get keyPath(){return info(this).path;}
    get autoIncrement(){return info(this).spec.auto;}
    get transaction(){return info(this).tx;}
    get indexNames(){const s=info(this);return names(s.deleted?[]:s.spec.indexes.map(x=>x.name));}
    add(value,k=undefined){required(arguments);return write(this,value,k,true);}
    put(value,k=undefined){required(arguments);return write(this,value,k,false);}
    delete(query){
      required(arguments);
      const {store,tx,t}=receiver(this);
      writable(t);
      const bounds=range(query,false);
      return enqueue(this,tx,active=>{
        const table=live(store,active);
        table.rows=table.rows.filter(row=>!inside(bounds,row.token));
        active.revision++;
      });
    }
    clear(){
      const {store,tx,t}=receiver(this);
      writable(t);
      return enqueue(this,tx,active=>{live(store,active).rows.length=0;active.revision++;});
    }
    index(name){
      required(arguments);
      const s=info(this);
      if(s.deleted||info(s.tx).done)fail("InvalidStateError");
      name=string(name);
      if(!s.handles.has(name)){
        const spec=s.spec.indexes.find(x=>x.name===name);
        if(!spec)fail("NotFoundError");
        s.handles.set(name,new IDBIndex(secret,this,spec));
      }
      return s.handles.get(name);
    }
    createIndex(name,path,options={}){
      required(arguments,2);
      const s=info(this), t=info(s.tx);
      if(s.deleted)fail("InvalidStateError");
      upgrade(t);
      name=string(name);
      const multi=!!options?.multiEntry, distinct=!!options?.unique;
      if(s.spec.indexes.some(x=>x.name===name))fail("ConstraintError");
      path=checkPath(path);
      if(multi && Array.isArray(path))fail("InvalidAccessError");
      const spec={name,path,multi,unique:distinct};
      s.spec.indexes.push(spec);
      t.created.add(spec);
      if(distinct)t.queue.push({request:null,work:()=>{
        unique(t,spec,s.spec.rows);
      }});
      const handle=this.index(name);
      t.undo.push(()=>{
        info(handle).deleted=true;
        s.spec.indexes.splice(s.spec.indexes.indexOf(spec),1);
      });
      return handle;
    }
    deleteIndex(name){
      required(arguments);
      const s=info(this);
      if(s.deleted)fail("InvalidStateError");
      upgrade(info(s.tx));
      name=string(name);
      const pos=s.spec.indexes.findIndex(x=>x.name===name);
      if(pos<0)fail("NotFoundError");
      const [removed]=s.spec.indexes.splice(pos,1);
      const handle=s.handles.get(name);
      if(handle)info(handle).deleted=true;
      info(s.tx).undo.push(()=>{
        if(handle)info(handle).deleted=false;
        s.spec.indexes.splice(pos,0,removed);
      });
      s.handles.delete(name);
    }
  }

  class IDBIndex {
    constructor(token,store,spec) {
      init(this,token,{store,spec,path:Array.isArray(spec.path)?spec.path.slice():spec.path});
    }
    get name(){return info(this).spec.name;}
    set name(v){rename(this,v);}
    get keyPath(){return info(this).path;}
    get objectStore(){return info(this).store;}
    get multiEntry(){return info(this).spec.multi;}
    get unique(){return info(this).spec.unique;}
  }
  for (const C of [IDBObjectStore,IDBIndex]) {
    Object.assign(C.prototype,{
      get(query){required(arguments);return read(this,query,"get");},
      getKey(query){required(arguments);return read(this,query,"key");},
      count(query=undefined){return read(this,query,"count");},
      getAllRecords(options=undefined){return read(this,options,"records");},
      getAll(query=undefined,count=undefined){return read(this,query,"all",count);},
      getAllKeys(query=undefined,count=undefined){return read(this,query,"keys",count);},
      openCursor(query=undefined,direction="next"){return openCursor(this,query,direction,true);},
      openKeyCursor(query=undefined,direction="next"){return openCursor(this,query,direction,false);},
    });
  }

  // Cursor iteration re-reads the live transaction snapshot after each
  // step, including writes queued by a previous success handler.
  function openCursor(source,query,direction,values) {
    const {tx}=receiver(source);
    const bounds=range(query);
    const data={source,tx,bounds,direction:validDirection(direction),values,positioned:false};
    const cursor=values?new IDBCursorWithValue(secret,data):new IDBCursor(secret,data);
    data.request=enqueue(source,tx,t=>step(cursor,t,1));
    return data.request;
  }

  function step(cursor,t,amount,next,primary) {
    const d=info(cursor), src=info(d.source), store=info(src.store||d.source);
    const table=live(store,t);
    // Success handlers can queue edits between steps. Rebuild only if the
    // image changed and resume strictly after the saved key pair.
    if(d.revision!==t.revision){
      d.entries=view(t,table,src.store?src.spec:null,d.bounds,d.direction);
      d.revision=t.revision;
      d.offset=0;
    }
    const sign=d.direction.startsWith("prev")?-1:1;
    while(d.offset<d.entries.length){
      const e=d.entries[d.offset++];
      if(d.token!==undefined){
        const compare=cmp(e.token,d.token)||
          (d.direction.endsWith("unique")?0:cmp(e.row.token,d.primaryToken));
        if(sign*compare<=0)continue;
      }
      if(next!==undefined) {
        const delta=cmp(e.token,next)||(primary===undefined?0:cmp(e.row.token,primary));
        if(sign*delta<0)continue;
      }
      if(--amount>0)continue;
      d.positioned=true;
      d.token=e.token;
      d.primaryToken=e.row.token;
      materialize(t,e.row);
      d.key=copyKey(e.key??e.row.primary);
      d.primary=copyKey(e.row.primary);
      d.value=d.values?clone(e.row.value):undefined;
      return cursor;
    }
    d.positioned=false;
    d.entries=null;
    return null;
  }

  function position(cursor,mutate=false) {
    const d=info(cursor);
    notActive(d.tx);
    const {t,store,owner}=receiver(d.source);
    if(mutate)writable(t);
    if(!d.positioned || (mutate&&!d.values))fail("InvalidStateError");
    return {d,t,store,owner};
  }
  function move(cursor,amount,k,pk) {
    const {d}=position(cursor);
    const next=k===undefined?undefined:key(k)[0];
    const primary=pk===undefined?undefined:key(pk)[0];
    if(next!==undefined){
      const delta=cmp(next,d.token)||(primary===undefined?0:cmp(primary,d.primaryToken));
      if((d.direction.startsWith("prev")?-1:1)*delta<=0)fail("DataError");
    }
    d.positioned=false;
    enqueue(d.source,d.tx,t=>step(cursor,t,amount,next,primary),d.request);
  }
  class IDBCursor{
    constructor(token,data) {init(this,token,data);}
    get source(){return info(this).source;}
    get direction(){return info(this).direction;}
    get key(){return info(this).key;}
    get primaryKey(){return info(this).primary;}
    get request(){return info(this).request;}
    advance(count){
      required(arguments);count=unsigned(count);
      if(count===0)throw new TypeError("Expected a positive count");
      move(this,count);
    }
    continue(value=undefined){move(this,1,value);}
    continuePrimaryKey(k,pk){
      required(arguments,2);
      const d=info(this);
      notActive(d.tx);
      receiver(d.source);
      if(!(d.source instanceof IDBIndex) || d.direction.endsWith("unique"))fail("InvalidAccessError");
      if(!d.positioned)fail("InvalidStateError");
      if(k===undefined||pk===undefined)fail("DataError");
      move(this,1,k,pk);
    }
    update(value){
      required(arguments);
      const {d,store,owner}=position(this,true);
      return write(owner,value,store.spec.path===null?d.primary:undefined,false,this);
    }
    delete(){
      const {d,store}=position(this,true);
      const token=d.primaryToken;
      return enqueue(this,d.tx,t=>{
        const table=live(store,t);
        const pos=find(table.rows,token);
        if(table.rows[pos]?.token===token){table.rows.splice(pos,1);t.revision++;}
      });
    }
  }
  class IDBCursorWithValue extends IDBCursor{
    get value(){return info(this).value;}
  }

  const api={IDBFactory,IDBKeyRange,IDBDatabase,IDBTransaction,IDBObjectStore,IDBIndex,IDBRecord,
             IDBRequest,IDBOpenDBRequest,IDBVersionChangeEvent,IDBCursor,IDBCursorWithValue};
  for(const [name,C] of Object.entries(api)){
    Object.defineProperty(C.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for(const key of Object.getOwnPropertyNames(C.prototype)){
      if(key!=="constructor")Object.defineProperty(C.prototype,key,{enumerable:true});
    }
    if(C!==IDBVersionChangeEvent)Object.defineProperty(C,"length",{value:0});
  }
  for(const name of ["only","lowerBound","upperBound","bound"])
    Object.defineProperty(IDBKeyRange,name,{enumerable:true});
  // Keep the original Web IDL method identities privately. Borrowed
  // methods use the implementation associated with a genuine receiver,
  // even if the window from which the method came no longer exists.
  const storeMethods=["get","getKey","count","getAll","getAllKeys","getAllRecords",
    "openCursor","openKeyCursor"];
  api.operations=[
    ...storeMethods.map(k=>IDBObjectStore.prototype[k]),
    ...storeMethods.map(k=>IDBIndex.prototype[k]),
    IDBObjectStore.prototype.put,IDBObjectStore.prototype.add,
    IDBObjectStore.prototype.delete,IDBObjectStore.prototype.clear,
    IDBObjectStore.prototype.createIndex,IDBObjectStore.prototype.deleteIndex,
    IDBObjectStore.prototype.index,
  ];
  const getState=WeakMap.prototype.get.bind(state);
  api.accepts=(receiver,slot)=>{
    const s=getState(receiver);
    if(!s || !s.spec)return false;
    return slot>=storeMethods.length && slot<storeMethods.length*2 ?
      s.store!==undefined : s.tx!==undefined;
  };
  api.indexedDB=new IDBFactory(secret);
  return api;
})
