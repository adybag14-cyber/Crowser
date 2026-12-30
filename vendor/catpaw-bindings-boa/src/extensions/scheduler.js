// The host timer advances one task at a time. Each turn lets the browser
// run its usual microtask checkpoint before choosing the next priority.
(emit) => {
  "use strict";
  const levels = ["user-blocking","user-visible","background"];
  const signals = new WeakMap(), controllers = new WeakMap(), events = new WeakMap();
  const secret = Symbol();
  const anySignal = AbortSignal.any.bind(AbortSignal);
  const later = setTimeout.bind(globalThis);
  const cancel = clearTimeout.bind(globalThis);
  const clock = performance.now.bind(performance);
  const microtask = queueMicrotask.bind(globalThis);

  function priority(value) {
    if (typeof value==="symbol") throw new TypeError("Invalid task priority");
    const text=String(value);
    if (!levels.includes(text)) throw new TypeError("Invalid task priority");
    return text;
  }
  function dictionary(options) {
    if (options==null) return {};
    if (Object(options)!==options) throw new TypeError("Expected task options");
    return options;
  }
  function record(map,receiver) {
    const value=map.get(receiver);
    if (!value) throw new TypeError("Illegal invocation");
    return value;
  }
  function attach(signal,level) {
    Object.setPrototypeOf(signal,TaskSignal.prototype);
    signals.set(signal,{level,children:new Set(),handler:null,updating:false});
    return signal;
  }
  function change(signal,level) {
    const state=record(signals,signal);
    if (state.updating) throw new DOMException("Priority change already in progress","NotAllowedError");
    if (state.level===level) return;
    state.updating=true;
    try {
      const previousPriority=state.level;
      state.level=level;
      emit(signal,new TaskPriorityChangeEvent("prioritychange",{previousPriority}));
      for (const child of state.children) {
        const value=child.deref();
        if (value) change(value,level);
        else state.children.delete(child);
      }
    } finally {state.updating=false}
  }
  class TaskPriorityChangeEvent extends Event {
    constructor(type,init) {
      super(type,init);
      events.set(this,priority(dictionary(init).previousPriority));
    }
    get previousPriority(){return record(events,this)}
  }
  class TaskSignal extends AbortSignal {
    constructor(){throw new TypeError("Illegal constructor")}
    static any(sources, options={}) {
      const out=anySignal(sources);
      const level=dictionary(options).priority;
      if (signals.has(level)) {
        const parent=record(signals,level);
        attach(out,parent.level);
        parent.children.add(new WeakRef(out));
        return out;
      }
      return attach(out,level===undefined?"user-visible":priority(level));
    }
    get priority(){return record(signals,this).level}
    get onprioritychange(){return record(signals,this).handler}
    set onprioritychange(value) {
      const state=record(signals,this);
      if (typeof value!=="function") {
        state.handler=null;
        if (state.listener) this.removeEventListener("prioritychange",state.listener);
        state.listener=null;
        return;
      }
      state.handler=value;
      if (!state.listener) {
        state.listener=e=>state.handler.call(this,e);
        this.addEventListener("prioritychange",state.listener);
      }
    }
  }
  class TaskController extends AbortController {
    constructor(options={}) {
      const requested=dictionary(options).priority;
      const level=requested===undefined?"user-visible":priority(requested);
      super();
      const signal=attach(super.signal,level);
      controllers.set(this,signal);
    }
    setPriority(value){change(record(controllers,this),priority(value))}
  }

  let scheduled=null, deadline=Infinity, active=null;
  const pending=new Set();
  function arm() {
    let first=Infinity;
    for (const item of pending) first=Math.min(first,item.time);
    if (first===deadline && scheduled!==null) return;
    if (scheduled!==null) cancel(scheduled);
    scheduled=null;
    deadline=first;
    if (first<Infinity) scheduled=later(pump,Math.min(2147483647,Math.max(0,Math.ceil(first-clock()))));
  }
  function rank(task) {
    const level=task.priority ?? signals.get(task.signal)?.level ?? "user-visible";
    return 2*levels.indexOf(level)+(task.continuation?0:1);
  }
  function pump() {
    scheduled=null;
    deadline=Infinity;
    const now=clock();
    let task=null, best=Infinity;
    // Priority is read at dispatch so setPriority also affects queued tasks.
    // Within each priority and continuation class the oldest ready task wins.
    for(const candidate of pending) {
      if (candidate.time>now) continue;
      const score=rank(candidate);
      if (score<best) {task=candidate;best=score}
    }
    if(!task){arm();return}
    pending.delete(task);
    const saved=active;
    active=task;
    try {
      if (task.signal?.aborted) task.reject(task.signal.reason);
      else {
        const callback=task.callback;
        task.resolve(callback===null ? undefined : callback());
      }
    }catch(e){task.reject(e)}
    finally{
      if(task.signal)task.signal.removeEventListener("abort",task.abort);
      // A yield continuation resumes from its promise reaction in the
      // current checkpoint. It inherits the original signal and priority.
      microtask(()=>{if(active===task)active=saved});
      arm();
    }
  }
  function enqueue(callback,signal,level,delay,continuation) {
    return new Promise((resolve,reject)=>{
      if(signal?.aborted){reject(signal.reason);return}
      const task={resolve,reject,signal,callback,priority:level,time:clock()+delay,continuation};
      if(signal){
        task.abort=()=>{pending.delete(task);reject(signal.reason);arm()};
        signal.addEventListener("abort",task.abort,{once:true});
      }
      pending.add(task);
      arm();
    });
  }
  class Scheduler {
    constructor(...args){if(args[0]!==secret)throw new TypeError("Illegal constructor")}
    postTask(callback,options={}) {
      try{
        if(this!==scheduler || typeof callback!=="function") throw new TypeError("Expected task callback");
        const opt=dictionary(options);
        const requested=opt.delay;
        const delay=requested===undefined?0:Math.trunc(+requested);
        if (!Number.isFinite(delay) || delay<0 || delay>=18446744073709551616) throw new TypeError("Invalid task delay");
        const p=opt.priority, level=p===undefined?undefined:priority(p);
        const signal=opt.signal;
        if (signal!==undefined && !(signal instanceof AbortSignal)) throw new TypeError("Invalid task signal");
        return enqueue(callback,signal,level,delay,false);
      }catch(e){return Promise.reject(e)}
    }
    yield(){
      if(this!==scheduler)return Promise.reject(new TypeError("Illegal invocation"));
      return enqueue(null,active?.signal,active?.priority,0,true);
    }
  }

  for(const Ctor of [Scheduler,TaskController,TaskSignal,TaskPriorityChangeEvent]){
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:Ctor.name,configurable:true});
    for(const name of Object.getOwnPropertyNames(Ctor.prototype)){
      if(name!=="constructor")Object.defineProperty(Ctor.prototype,name,{enumerable:true});
    }
  }
  Object.defineProperty(TaskSignal,"any",{enumerable:true});
  const scheduler=new Scheduler(secret);
  return {scheduler,Scheduler,TaskSignal,TaskController,TaskPriorityChangeEvent};
}
