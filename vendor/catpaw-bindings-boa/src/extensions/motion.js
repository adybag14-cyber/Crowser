(read, update, clock, create, fields, BaseEvent) => {
  "use strict";
  const created=new WeakMap();
  function init(obj, options, transition) {
    const name=transition?options?.propertyName:options?.animationName;
    const elapsed=Number(options?.elapsedTime??0);
    if(!Number.isFinite(elapsed)) throw new TypeError("Non-finite elapsed time");
    created.set(obj,[transition, name===undefined?"":String(name),
      options?.pseudoElement===undefined?"":String(options.pseudoElement), elapsed]);
  }
  function detail(obj, transition){
    const values=created.get(obj)??fields(obj);
    if(values[0]!==transition)throw new TypeError("Illegal invocation");
    return values;
  }
  class AnimationEvent extends BaseEvent {
    constructor(type,options={}) {
      if(!arguments.length)throw new TypeError("Missing event type");
      super(type,options);init(this,options,false);
    }
    get animationName(){return detail(this,false)[1];}
    get pseudoElement(){return detail(this,false)[2];}
    get elapsedTime(){return detail(this,false)[3];}
    get [Symbol.toStringTag](){return "AnimationEvent";}
  }
  class TransitionEvent extends BaseEvent {
    constructor(type,options={}) {
      if(!arguments.length)throw new TypeError("Missing event type");
      super(type,options);init(this,options,true);
    }
    get propertyName(){return detail(this,true)[1];}
    get pseudoElement(){return detail(this,true)[2];}
    get elapsedTime(){return detail(this,true)[3];}
    get [Symbol.toStringTag](){return "TransitionEvent";}
  }
  const token=Symbol(), targets=new WeakMap(), states=new WeakMap();
  let sequence=0;
  const keyframes=new WeakMap();
  const timeline={
    get currentTime(){return clock();},
    get [Symbol.toStringTag](){return "DocumentTimeline";}
  };
  function state(a){
    const s=states.get(a);
    if(!s) throw new TypeError("Illegal invocation");
    return s;
  }
  function limit(s){return Math.max(0,s.delay+s.duration*s.iterations);}
  function send(a,value,hold,overridePlayState=false){
    const s=state(a);
    if(value!==null && !Number.isFinite(value)) throw new TypeError("Expected finite time");
    update(s.target,s.slot,s.transition,value,hold,overridePlayState);
    s.idle=value===null;
    s.hold=hold?value:null;
    s.start=clock()-(value??0);
  }
  class Effect {
    constructor(owner){this.owner=owner;}
    get target(){return state(this.owner).target;}
    get pseudoElement(){return null;}
    get composite(){return state(this.owner).composite??"replace";}
    get iterationComposite(){return state(this.owner).iterationComposite??"replace";}
    getKeyframes(){
      const s=state(this.owner);
      if (s.frames) return s.frames.map(f=>({...f}));
      const style=s.target.ownerDocument.createElement("div").style;
      return s.steps.map(([offset,easing,text])=>{
        const frame={offset,computedOffset:offset,easing,composite:"auto"};
        style.cssText=text;
        for(let i=0;i<style.length;i++) {
          const name=style.item(i);
          const key=name.startsWith("--")?name:name.replace(/-([a-z])/g,(_,x)=>x.toUpperCase());
          frame[key]=style.getPropertyValue(name);
        }
        return frame;
      });
    }
    getTiming(){
      const {delay,duration,iterations,fill,direction,easing}=state(this.owner);
      return {delay,duration,iterations,iterationStart:0,endDelay:0,fill,direction,easing};
    }
    getComputedTiming(){
      const t=this.getTiming();
      const localTime=this.owner.currentTime;
      const activeDuration=t.duration*t.iterations;
      const endTime=Math.max(0,t.delay+activeDuration);
      const n=localTime==null?null:Math.min(t.iterations,Math.max(0,(localTime-t.delay)/t.duration));
      const currentIteration=n==null?null:Math.max(0,Math.floor(n)-(n===t.iterations && n%1===0?1:0));
      let progress=n==null?null:n-currentIteration;
      if ((localTime<t.delay && !["both","backwards"].includes(t.fill)) ||
          (localTime>=endTime && !["both","forwards"].includes(t.fill))) progress=null;
      const reflected=t.direction==="reverse" ||
        (t.direction==="alternate" && currentIteration%2===1) ||
        (t.direction==="alternate-reverse" && currentIteration%2===0);
      if (progress!==null && reflected) progress=1-progress;
      return {...t,localTime,activeDuration,endTime,currentIteration:progress===null?null:currentIteration,progress};
    }
    get [Symbol.toStringTag](){return "KeyframeEffect";}
  }
  class Animation extends EventTarget {
    constructor(key,s){
      if(key!==token) throw new TypeError("A CSS effect is required");
      super();
      s.effect=new Effect(this);s.idle=false;
      states.set(this,s);this.id="";
    }
    get effect(){return state(this).effect;}
    get timeline(){return timeline;}
    get startTime(){const s=state(this);return s.hold!==null||s.idle?null:s.start;}
    set startTime(value){
      if (value===null) this.pause();
      else send(this, clock()-Number(value),false,state(this).hold!==null);
    }
    get currentTime(){
      const s=state(this);
      if (s.idle) return null;
      return s.hold??Math.min(limit(s),clock()-s.start);
    }
    set currentTime(value){
      if(value===null) {this.cancel();return;}
      send(this,Number(value),state(this).hold!==null);
    }
    get playState(){
      const s=state(this);
      if (s.idle) return "idle";
      if (s.hold!==null) return "paused";
      return this.currentTime>=limit(s)?"finished":"running";
    }
    get pending(){return false;}
    get ready(){const s=state(this);return s.ready??=Promise.resolve(this);}
    get finished(){
      const s=state(this);
      if (!s.finished) {
        s.finished=new Promise((resolve,reject)=>{
          const tick=()=>{
            if (s.tick!==tick) return;
            if(s.idle) {s.tick=null;reject(new DOMException("Animation canceled","AbortError"));return;}
            if(this.playState==="finished") {s.tick=null;resolve(this);this.dispatchEvent(new Event("finish"));return;}
            if(s.hold===null) requestAnimationFrame(tick);
          };
          s.tick=tick;
          queueMicrotask(tick);
        });
      }
      return s.finished;
    }
    pause(){send(this,this.currentTime??0,true,true);}
    play(){
      const s=state(this);
      const restart=this.playState==="finished"||s.idle;
      const wasPaused=s.hold!==null;
      if(restart) s.finished=null;
      send(this,restart?0:this.currentTime,false,true);
      if(wasPaused && s.tick) queueMicrotask(s.tick);
    }
    finish(){
      const end=limit(state(this));
      if(!Number.isFinite(end)) throw new DOMException("The animation repeats indefinitely","InvalidStateError");
      send(this,end,false);
      state(this).tick?.();
    }
    cancel(){
      if (state(this).idle) return;
      send(this,null,false);
      state(this).tick?.();
      this.dispatchEvent(new Event("cancel"));
    }
    get [Symbol.toStringTag](){return "Animation";}
  }
  class CSSAnimation extends Animation {
    get animationName(){return state(this).name;}
    get [Symbol.toStringTag](){return "CSSAnimation";}
  }
  class CSSTransition extends Animation {
    get transitionProperty(){return state(this).name;}
    get [Symbol.toStringTag](){return "CSSTransition";}
  }
  function list(root,subtree) {
    const result=[];
    for (const item of read()) {
      const [target,slot,transition,name,start,duration,delay,iterations,hold,direction,fill,easing,serial,steps]=item;
      if (target!==root && (!subtree || !root.contains(target))) continue;
      let map=targets.get(target);
      if (!map) {map=new Map();targets.set(target,map);}
      const key=serial===null?String(transition)+"/"+slot+"/"+name:"script/"+serial;
      const config=serial!==null?keyframes.get(target)?.get(serial):null;
      const data={target,slot,transition,name,start,duration,delay,iterations,hold,direction,fill,easing,steps,
        ...config};
      let handle=map.get(key);
      if (!handle || state(handle).idle) {
        const Ctor=serial!==null?Animation:transition?CSSTransition:CSSAnimation;
        handle=new Ctor(token,data);
        map.set(key,handle);
      } else Object.assign(state(handle),data);
      if (handle.playState!=="finished" || ["both","forwards"].includes(state(handle).fill))
        result.push(handle);
    }
    return result.sort((a,b)=>{
      const first=state(a),second=state(b);
      if(first.target!==second.target)
        return first.target.compareDocumentPosition(second.target)&4?-1:1;
      if(first.transition!==second.transition)return first.transition?-1:1;
      return first.slot-second.slot;
    });
  }
  const reserved = new Set(["offset","easing","composite","computedOffset"]);
  function frames(input) {
    if(input==null)return [];
    if(Object(input)!==input)throw new TypeError("Expected keyframes");
    let records=[];
    if(typeof input[Symbol.iterator]==="function") {
      records=Array.from(input,obj=>({...obj}));
    } else {
      const grouped=new Map();
      for (const name of Object.keys(input)) {
        if(reserved.has(name))continue;
        const values=Array.isArray(input[name])?input[name]:[input[name]];
        values.forEach((value,i)=>{
          const offset=values.length===1?1:i/(values.length-1);
          if(!grouped.has(offset)) grouped.set(offset,{});
          grouped.get(offset)[name]=value;
        });
      }
      const offsets=[...grouped.keys()].sort((a,b)=>a-b);
      records=offsets.map((x,i)=>{
        const r=grouped.get(x);
        r.offset=input.offset===undefined?x:Array.isArray(input.offset)?input.offset[i]:i===0?input.offset:null;
        for(const field of ["easing","composite"]){
          const v=input[field];
          if(v!==undefined)r[field]=Array.isArray(v)?v[i%v.length]:v;
        }
        return r;
      });
    }
    let previous=0;
    for(const r of records){
      r.offset=r.offset==null?null:Number(r.offset);
      if(r.offset!==null){
        if(!Number.isFinite(r.offset)||r.offset<previous||r.offset>1)
          throw new TypeError("Keyframes require nondecreasing offsets in [0,1]");
        previous=r.offset;
      }
      r.computedOffset=r.offset;
      r.easing=String(r.easing??"linear");
      if(!CSS.supports("animation-timing-function",r.easing))throw new TypeError("Invalid keyframe easing");
      r.composite=r.composite??"auto";
      if(!["auto","replace","add","accumulate"].includes(r.composite))throw new TypeError("Invalid keyframe composite");
    }
    if(records.length){
      records[records.length-1].computedOffset??=1;
      if(records.length>1)records[0].computedOffset??=0;
      let start=0;
      for(let end=1;end<records.length;end++){
        if(records[end].computedOffset===null)continue;
        const delta=records[end].computedOffset-records[start].computedOffset;
        for(let i=start+1;i<end;i++)
          records[i].computedOffset=records[start].computedOffset+delta*(i-start)/(end-start);
        start=end;
      }
    }
    return records;
  }

  function animate(input,options={}) {
    const items=frames(input);
    const opts=typeof options==="number"?{duration:options}:options??{};
    const duration=opts.duration===undefined||opts.duration==="auto"?0:Number(opts.duration);
    const delay=Number(opts.delay??0),iterations=Number(opts.iterations??1);
    if(!Number.isFinite(duration)||duration<0||!Number.isFinite(delay)||!(iterations>=0))
      throw new TypeError("Invalid animation timing");
    const direction=String(opts.direction??"normal");
    const composite=String(opts.composite??"replace");
    const iterationComposite=String(opts.iterationComposite??"replace");
    if(!["replace","add","accumulate"].includes(composite)||
       !["replace","accumulate"].includes(iterationComposite))
      throw new TypeError("Invalid animation composition");
    const fill=String(opts.fill??"auto"),easing=String(opts.easing??"linear");
    if(!["none","auto","forwards","backwards","both"].includes(fill) ||
        !["normal","reverse","alternate","alternate-reverse"].includes(direction) ||
        !CSS.supports("animation-timing-function",easing))
      throw new TypeError("Invalid animation timing function, direction or fill");
    const style=this.ownerDocument.createElement("div").style;
    const blocks=items.map(r=>{
      style.cssText="";
      for(const k of Object.keys(r)) {
        if(reserved.has(k))continue;
        const name=k.startsWith("--")?k:k==="cssFloat"?"float":k.replace(/[A-Z]/g,c=>"-"+c.toLowerCase());
        style.setProperty(name,String(r[k]));
      }
      if (r.easing!=="linear")style.setProperty("animation-timing-function",r.easing);
      if (r.composite!=="auto")style.setProperty("animation-composition",r.composite);
      return [r.computedOffset,style.cssText];
    });
    style.cssText="";
    for(const [name,value] of [["duration",duration+"ms"],["delay",delay+"ms"],["direction",direction],
        ["composition",composite],["iteration-count",iterations===Infinity?"infinite":String(iterations)],
        ["fill-mode",fill==="auto"?"none":fill],["timing-function",easing]]) {
      style.setProperty("animation-"+name,value);
    }
    const serial=++sequence;
    if(!create(this,serial,blocks,style.cssText,iterationComposite==="accumulate"))throw new DOMException("An animation requires a styled target","InvalidStateError");
    if(!keyframes.has(this))keyframes.set(this,new Map());
    const record={frames:items,serial,easing,duration,iterations,fill,delay,direction,composite,iterationComposite};
    keyframes.get(this).set(serial,record);
    list(this,false);
    const animation=targets.get(this)?.get("script/"+serial);
    if(!animation) throw new DOMException("Animation could not be started","InvalidStateError");
    animation.id=String(opts.id??"");
    return animation;
  }
  return {Animation,CSSAnimation,CSSTransition,AnimationEvent,TransitionEvent,timeline,list,animate};
}
