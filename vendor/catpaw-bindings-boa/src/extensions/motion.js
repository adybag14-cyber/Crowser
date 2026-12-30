(read, update, clock, create, fields, BaseEvent, installSampler) => {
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
  const timelines=new WeakMap();
  function timelineState(object) {
    const s=timelines.get(object);
    if(!s) throw new TypeError("A timeline is required");
    return s;
  }
  function timelineAxis(value="block"){
    const axis=String(value);
    if(!["block","inline","x","y"].includes(axis)) throw new TypeError("Invalid scroll axis");
    return axis;
  }
  function dictionary(value) {
    if(value!=null && Object(value)!==value)throw new TypeError("Expected an options dictionary");
    return value??{};
  }
  function element(value) {
    // Accept DOM elements from another realm too.
    if(value==null)throw new TypeError("Expected an element");
    Element.prototype.hasAttribute.call(value,"");
    return value;
  }
  function axesOf(style,axis) {
    const mode=style.writingMode||"horizontal-tb";
    const vertical=mode!=="horizontal-tb";
    const x=axis==="x" || (axis==="block"&&vertical) || (axis==="inline"&&!vertical);
    const backwards=x?(vertical?mode.endsWith("-rl"):style.direction==="rtl"):
      vertical && ((mode==="sideways-lr")!==(style.direction==="rtl"));
    return {x,backwards};
  }
  function scrolling(node,style,x) {
    if(style.display==="none"||style.display==="contents"||style.display==="inline")return false;
    if(node===node.ownerDocument.scrollingElement)return true;
    return ["auto","scroll","hidden","overlay"].includes(x?style.overflowX:style.overflowY);
  }
  function sourceFor(s){
    if(!s.subject)return s.source;
    const target=s.subject;
    if(!target.isConnected)return null;
    const own=getComputedStyle(target);
    if(own.display==="none"||own.display==="contents")return null;
    const root=target.ownerDocument.scrollingElement;
    for(let el=target.parentElement??target.getRootNode().host;el;
        el=el.parentElement??el.getRootNode().host){
      const style=getComputedStyle(el);
      if(style.display==="none") return null;
      if(el===root)return root;
      if(scrolling(el,style,axesOf(style,s.axis).x))return el;
    }
    return null;
  }
  function parseInset(option="auto"){
    const values=typeof option==="string"?option.trim().split(/\s+/):
      option!=null && typeof option[Symbol.iterator]==="function"?Array.from(option):[];
    if(values.length===0||values.length>2)throw new TypeError("Expected one or two insets");
    const result=values.map(v=>{
      if(v instanceof CSSUnitValue){
        if(v.unit==="percent")return [v.value,"%"];
        if(v.unit==="px")return [v.value,"px"];
        try{return [v.to("px").value,"px"];}catch{}
        throw new TypeError("Inset must be an absolute length or a percentage");
      }
      const text=String(v).toLowerCase();
      if(text==="auto")return null;
      const m=/^([+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)(px|%|pt|pc|mm|cm|in|q)?$/.exec(text);
      if(!m||!Number.isFinite(+m[1])||(!m[2]&&+m[1]!==0))
        throw new TypeError("Invalid view timeline inset");
      if(!m[2]||m[2]==="px"||m[2]==="%")return [+m[1],m[2]||"px"];
      return [new CSSUnitValue(+m[1],m[2]).to("px").value,"px"];
    });
    if(result.length===1)result.push(result[0]);
    return result;
  }
  function insetPixels(v,property,length) {
    if(!v){
      const number=parseFloat(property);
      if(!Number.isFinite(number))return 0;
      return property.endsWith("%")?number*length/100:number;
    }
    return v[1]==="%"?v[0]*length/100:v[0];
  }
  function metrics(s){
    const el=sourceFor(s);
    if(!el?.isConnected)return null;
    const style=getComputedStyle(el);
    const {x,backwards}=axesOf(style,s.axis);
    if(!scrolling(el,style,x))return null;
    const root=el===el.ownerDocument.scrollingElement;
    const port=x?el.clientWidth:el.clientHeight;
    const range=(x?el.scrollWidth:el.scrollHeight)-port;
    if(port<=0||range<=0)return null;
    const pos=Math.abs(x?el.scrollLeft:el.scrollTop);
    const scroll=[0,range];
    if(!s.subject)return {pos,scroll,normal:scroll};
    const rect=s.subject.getBoundingClientRect();
    const start=x?"Left":"Top",end=x?"Right":"Bottom";
    const inset=(i,key)=>insetPixels(s.inset[i],style["scrollPadding"+key],port);
    const leading=inset(0,backwards?end:start);
    const trailing=inset(1,backwards?start:end);
    const base=root?0:(x?el.getBoundingClientRect().left+el.clientLeft:el.getBoundingClientRect().top+el.clientTop);
    const subject=pos+(backwards?base+port-(x?rect.right:rect.bottom):(x?rect.left:rect.top)-base);
    const size=x?rect.width:rect.height;
    const first=subject-port+trailing,last=subject+size-leading;
    const a=subject-leading,b=first+size;
    const lo=Math.min(a,b),hi=Math.max(a,b);
    const cover=[first,last];
    return {pos,scroll,cover,normal:cover,contain:[lo,hi],entry:[first,lo],exit:[hi,last],
      "entry-crossing":[first,b],"exit-crossing":[a,last]};
  }
  function progress(object,range="normal"){
    const state=timelineState(object);
    if(!state.axis)return clock()-state.origin;
    const m=metrics(state);
    const key=String(range)||"normal";
    if(!m || !Object.prototype.hasOwnProperty.call(m,key) || !Array.isArray(m[key]))return null;
    const [a,b]=m[key];
    return b===a?null:CSS.percent(100*(m.pos-a)/(b-a));
  }
  class AnimationTimeline {
    constructor(key,s) {
      if(key!==token)throw new TypeError("Illegal constructor");
      timelines.set(this,s);
    }
    get currentTime(){return progress(this);}
    getCurrentTime(range="normal"){return progress(this,range);}
    get duration(){return timelineState(this).axis?CSS.percent(100):null;}
    get [Symbol.toStringTag](){return "AnimationTimeline";}
  }
  class DocumentTimeline extends AnimationTimeline {
    constructor(options={}){
      const origin=Number(dictionary(options).originTime??0);
      if(!Number.isFinite(origin))throw new TypeError("A finite origin is required");
      super(token,{origin});
    }
    get [Symbol.toStringTag](){return "DocumentTimeline";}
  }
  class ScrollTimeline extends AnimationTimeline {
    constructor(options={},settings){
      if(options===token){super(token,settings);return;}
      const opts=dictionary(options);
      const axis=timelineAxis(opts.axis),raw=opts.source;
      const source=raw===undefined?document.scrollingElement:raw===null?null:element(raw);
      super(token,{source,axis});
    }
    get source(){return sourceFor(timelineState(this));}
    get axis(){return timelineState(this).axis;}
    get [Symbol.toStringTag](){return "ScrollTimeline";}
  }
  class ViewTimeline extends ScrollTimeline {
    constructor(options){
      const opts=dictionary(options);
      const axis=timelineAxis(opts.axis),inset=parseInset(opts.inset),subject=element(opts.subject);
      super(token,{axis,inset,subject});
    }
    get subject(){return timelineState(this).subject;}
    get startOffset(){const m=metrics(timelineState(this));return m?CSS.px(m.cover[0]):null;}
    get endOffset(){const m=metrics(timelineState(this));return m?CSS.px(m.cover[1]):null;}
    get [Symbol.toStringTag](){return "ViewTimeline";}
  }
  const timeline=new DocumentTimeline();
  // The rendering loop visits live scroll-driven animations before
  // author frame callbacks. It does not poll when the page is idle.
  const driven=new Set();
  function sampleOne(a,force=false){
    const s=state(a);
    if(s.idle||!s.driven||s.sampling)return;
    s.sampling=true;
    try{
      const progress=s.driver.currentTime;
      const time=s.frozen??(progress==null?null:progress.value-s.offset);
      s.percent=time;
      if(force||time!==s.lastApplied){
        const ms=time==null?0:time*limit(s)/100;
        if(Number.isFinite(ms)) {
          update(s.target,s.slot,false,ms,true,true);
          s.lastApplied=time;
        }
      }
    }finally{s.sampling=false;}
  }
  function sampleAll(){
    for(const ref of [...driven]){
      const handle=ref.deref();
      if(!handle || state(handle).idle || !state(handle).driven){driven.delete(ref);continue;}
      sampleOne(handle);
    }
    if(!driven.size)installSampler(null);
  }
  function attach(a,driver){
    const s=state(a);
    if(s.reference)driven.delete(s.reference);
    s.driver=driver;
    s.driven=!!timelines.get(driver)?.axis;
    if(s.driven){
      s.offset=0;s.frozen=null;s.percent=null;s.hold=null;s.lastApplied=undefined;
      s.reference=new WeakRef(a);
      driven.add(s.reference);
      if(driven.size===1)installSampler(sampleAll);
      sampleOne(a,true);
    }else if(!driven.size)installSampler(null);
  }
  function percentage(value){
    if(!(value instanceof CSSUnitValue) || value.unit!=="percent" || !Number.isFinite(value.value))
      throw new DOMException("Expected a percentage time","NotSupportedError");
    return value.value;
  }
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
      const s=state(this.owner);
      const {delay,duration,iterations,fill,direction,easing}=s;
      return {delay,duration:s.autoDuration?"auto":duration,iterations,iterationStart:0,endDelay:0,fill,direction,easing};
    }
    getComputedTiming(){
      const s=state(this.owner);
      const t=this.getTiming();
      const exposed=this.owner.currentTime;
      const localTime=s.driven&&exposed!=null?exposed.value*limit(s)/100:exposed;
      t.duration=s.duration;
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
      if(s.driven){
        const pct=value=>CSS.percent(endTime>0?value*100/endTime:0);
        return {...t,duration:pct(t.duration),localTime:exposed,activeDuration:pct(activeDuration),
          endTime:pct(endTime),currentIteration:progress===null?null:currentIteration,progress};
      }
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
    get timeline(){return state(this).driver??timeline;}
    set timeline(value){
      const s=state(this);
      if(value===this.timeline)return;
      if(!timelines.has(value))throw new TypeError("Expected an animation timeline");
      if(s.transition)throw new DOMException("Cannot change a CSS transition timeline","NotSupportedError");
      const before=this.currentTime;
      const time=s.driven&&before!=null?before.value*limit(s)/100:before;
      attach(this,value);
      if(!s.driven&&!s.idle)send(this,time??0,false,true);
    }
    get startTime(){
      const s=state(this);
      if(s.idle)return null;
      if(s.driven)return s.frozen===null?CSS.percent(s.offset):null;
      return s.hold!==null?null:s.start-(timelineState(this.timeline).origin??0);
    }
    set startTime(value){
      const s=state(this);
      if(s.driven&&value!==null){
        s.offset=percentage(value);s.frozen=null;s.idle=false;sampleOne(this,true);return;
      }
      if (value===null) this.pause();
      else send(this, this.timeline.currentTime-Number(value),false,state(this).hold!==null);
    }
    get currentTime(){
      const s=state(this);
      if (s.idle) return null;
      if(s.driven){
        sampleOne(this);
        return s.percent===null?null:CSS.percent(s.percent);
      }
      return s.hold??Math.min(limit(s),clock()-s.start);
    }
    set currentTime(value){
      if(value===null) {this.cancel();return;}
      const s=state(this);
      if(s.driven){
        const n=percentage(value);
        if(s.frozen!==null)s.frozen=n;
        else s.offset=(s.driver.currentTime?.value??0)-n;
        s.idle=false;sampleOne(this,true);
        return;
      }
      send(this,Number(value),s.hold!==null);
    }
    get playState(){
      const s=state(this);
      if (s.idle) return "idle";
      if(s.driven){
        if(s.frozen!==null)return "paused";
        return (this.currentTime?.value??0)>=100?"finished":"running";
      }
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
            if(s.driven?s.frozen===null:s.hold===null)requestAnimationFrame(tick);
          };
          s.tick=tick;
          queueMicrotask(tick);
        });
      }
      return s.finished;
    }
    pause(){
      const s=state(this);
      if(s.driven){s.frozen=this.currentTime?.value??0;sampleOne(this,true);return;}
      send(this,this.currentTime??0,true,true);
    }
    play(){
      const s=state(this);
      if(s.driven){
        if(s.idle){s.idle=false;attach(this,s.driver);}
        if(s.frozen!==null)s.offset=(s.driver.currentTime?.value??0)-s.frozen;
        s.frozen=null;sampleOne(this,true);
        if(s.tick)queueMicrotask(s.tick);
        return;
      }
      const restart=this.playState==="finished"||s.idle;
      const wasPaused=s.hold!==null;
      if(restart) s.finished=null;
      send(this,restart?0:this.currentTime,false,true);
      if(wasPaused && s.tick) queueMicrotask(s.tick);
    }
    finish(){
      const end=limit(state(this));
      if(!Number.isFinite(end)) throw new DOMException("The animation repeats indefinitely","InvalidStateError");
      if(state(this).driven)this.currentTime=CSS.percent(100);
      else send(this,end,false);
      state(this).tick?.();
    }
    cancel(){
      if (state(this).idle) return;
      const s=state(this);
      if(s.reference){
        driven.delete(s.reference);
        if(!driven.size)installSampler(null);
      }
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
    const driver=opts.timeline===undefined?timeline:opts.timeline;
    if(!timelines.has(driver))throw new TypeError("Expected an animation timeline");
    const driven=!!timelineState(driver).axis;
    const autoDuration=opts.duration===undefined||opts.duration==="auto";
    const duration=autoDuration?(driven?1000:0):Number(opts.duration);
    const delay=Number(opts.delay??0),iterations=Number(opts.iterations??1);
    if(!Number.isFinite(duration)||duration<0||!Number.isFinite(delay)||!(iterations>=0))
      throw new TypeError("Invalid animation timing");
    if(driven&&!Number.isFinite(iterations))
      throw new TypeError("A scroll-linked effect needs finite iterations");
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
    const record={frames:items,serial,easing,duration,iterations,fill,delay,direction,composite,iterationComposite,autoDuration:driven&&autoDuration};
    keyframes.get(this).set(serial,record);
    list(this,false);
    const animation=targets.get(this)?.get("script/"+serial);
    if(!animation) throw new DOMException("Animation could not be started","InvalidStateError");
    if(driver!==timeline)attach(animation,driver);
    animation.id=String(opts.id??"");
    return animation;
  }
  return {AnimationTimeline,DocumentTimeline,ScrollTimeline,ViewTimeline,
    Animation,CSSAnimation,CSSTransition,AnimationEvent,TransitionEvent,timeline,list,animate};
}
