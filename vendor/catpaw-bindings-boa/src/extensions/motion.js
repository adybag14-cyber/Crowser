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
          if(s.slot==null)renderEffect(s);
          if(s.slot!=null)update(s.target,s.slot,false,ms,true,true);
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
  function limit(s){return Math.max(0,s.delay+durationOf(s)+(s.endDelay??0));}
  function send(a,value,hold,overridePlayState=false){
    const s=state(a);
    if(value!==null && !Number.isFinite(value)) throw new TypeError("Expected finite time");
    if(value===null)unmount(s);
    else {
      if(s.slot==null)renderEffect(s);
      if(s.slot!=null)update(s.target,s.slot,s.transition,value,hold,overridePlayState);
    }
    s.idle=value===null;
    s.hold=hold?value:null;
    s.start=clock()-(value??0);
  }
  const effects=new WeakMap();
  function effectState(e){
    const s=effects.get(e);
    if(!s) throw new TypeError("A keyframe effect is required");
    return s;
  }
  function durationOf(s){return s.iterations===0||s.duration===0?0:s.iterations*s.duration;}
  function timingOptions(input,driven=false){
    const opts=typeof input==="number"?{duration:input}:dictionary(input);
    const autoDuration=opts.duration===undefined || opts.duration==="auto";
    const duration=autoDuration?(driven?1000:0):Number(opts.duration);
    const delay=Number(opts.delay??0),endDelay=Number(opts.endDelay??0);
    const iterationStart=Number(opts.iterationStart??0),iterations=Number(opts.iterations??1);
    if(!(duration>=0)||!Number.isFinite(delay)||!Number.isFinite(endDelay)||
       !Number.isFinite(iterationStart)||iterationStart<0||!(iterations>=0)||
       (driven&&(!Number.isFinite(iterations)||!Number.isFinite(duration))))throw new TypeError("Invalid animation timing");
    const direction=String(opts.direction??"normal"),fill=String(opts.fill??"auto");
    const composite=String(opts.composite===undefined?"replace":opts.composite);
    const iterationComposite=String(opts.iterationComposite??"replace");
    if(!["replace","add","accumulate"].includes(composite)||
       !["replace","accumulate"].includes(iterationComposite))
      throw new TypeError("Invalid animation composition");
    const easing=String(opts.easing??"linear");
    if(!["none","auto","forwards","backwards","both"].includes(fill) ||
        !["normal","reverse","alternate","alternate-reverse"].includes(direction) ||
        !CSS.supports("animation-timing-function",easing) ||
        /^(inherit|initial|unset|revert|revert-layer)$/i.test(easing.trim()))
      throw new TypeError("Invalid animation timing function, direction or fill");
    const style=document.createElement("div").style;
    const normalized=normalizedEasing(style,easing);
    return {autoDuration,duration,delay,endDelay,iterationStart,iterations,direction,fill,
            composite,iterationComposite,easing:normalized||easing};
  }
  function pseudo(value) {
    if(value==null)return null;
    const raw=String(value);
    const match=/^(:{1,2})([a-z_-][a-z0-9_-]*)(\([^()]+\))?$/i.exec(raw);
    if(match){
      const name=match[2].toLowerCase(),args=match[3]??"";
      if(!args&&["before","after","first-letter","first-line"].includes(name))return "::"+name;
      if(match[1]==="::"){
        const text="::"+name+args;
        if((args&&["view-transition-old","view-transition-new","view-transition-group","view-transition-image-pair","highlight"].includes(name))||
           (!args&&["selection","marker","placeholder","file-selector-button","backdrop","view-transition",
                     "spelling-error","grammar-error","target-text"].includes(name))||
           CSS.supports("selector("+text+")"))return text;
      }
    }
    throw new DOMException("Invalid pseudo-element","SyntaxError");
  }
  function effectTiming(s){
    const {delay,duration,iterations,fill,direction,easing}=s;
    return {delay,duration:s.autoDuration?"auto":duration,iterations,iterationStart:s.iterationStart??0,
      endDelay:s.endDelay??0,fill,direction,easing};
  }
  function effectFrames(s){
    if(s.frames)return s.frames.map(f=>({...f}));
    const style=s.target.ownerDocument.createElement("div").style;
    return s.steps.map(([offset,easing,text])=>{
      const frame={offset,computedOffset:offset,easing,composite:"auto"};
      style.cssText=text;
      for(let i=0;i<style.length;i++){
        const name=style.item(i);
        const key=name.startsWith("--")?name:name.replace(/-([a-z])/g,(_,x)=>x.toUpperCase());
        frame[key]=style.getPropertyValue(name);
      }
      return frame;
    });
  }
  function computedTiming(s){
    const t=effectTiming(s);
    const exposed=s.owner?.currentTime??null;
    const localTime=s.driven&&exposed!=null?exposed.value*limit(s)/100:exposed;
    t.duration=s.duration;
    const activeDuration=durationOf(s),endTime=limit(s);
    const boundary=x=>Math.max(0,Math.min(x,endTime));
    const before=localTime!=null&&localTime<boundary(t.delay);
    const after=localTime!=null&&localTime>=boundary(t.delay+activeDuration);
    const present=localTime!=null&&(!before||["both","backwards"].includes(t.fill))&&
      (!after||["both","forwards"].includes(t.fill));
    let progress=null,currentIteration=null;
    if(present){
      const elapsed=before?Math.max(localTime-t.delay,0):
        after?Math.max(0,Math.min(localTime-t.delay,activeDuration)):Math.max(0,localTime-t.delay);
      const n=t.duration===0?(before?0:t.iterations):elapsed/t.duration;
      const overall=n+t.iterationStart;
      let portion=Number.isFinite(overall)?overall%1:t.iterationStart%1;
      if(portion===0 && elapsed===activeDuration && t.iterations!==0 && !before)portion=1;
      currentIteration=after&&t.iterations===Infinity?Infinity:Math.max(0,Math.floor(overall)-(portion===1?1:0));
      const reversed=t.direction==="reverse" ||
        (t.direction==="alternate" && currentIteration%2===1) ||
        (t.direction==="alternate-reverse" && currentIteration%2===0);
      progress=reversed?1-portion:portion;
    }
    if(s.driven){
      const pct=value=>CSS.percent(endTime>0?value*100/endTime:0);
      return {...t,duration:pct(t.duration),localTime:exposed,activeDuration:pct(activeDuration),
        endTime:pct(endTime),currentIteration,progress};
    }
    return {...t,localTime,activeDuration,endTime,currentIteration,progress};
  }
  class AnimationEffect {
    constructor(key){if(key!==token)throw new TypeError("Illegal constructor");}
    getTiming(){return effectTiming(effectState(this));}
    getComputedTiming(){return computedTiming(effectState(this));}
    updateTiming(options={}){
      const s=effectState(this),next=effectTiming(s);
      const values=dictionary(options);
      for(const key of Object.keys(next)){
        const v=values[key];
        if(v!==undefined)next[key]=v;
      }
      next.composite=s.composite;next.iterationComposite=s.iterationComposite;
      editEffect(s,timingOptions(next,s.driven));
    }
    get [Symbol.toStringTag](){return "AnimationEffect";}
  }
  class KeyframeEffect extends AnimationEffect {
    constructor(target,keyframes,options={}){
      super(token);
      if(target===token){effects.set(this,keyframes);return;}
      if(arguments.length===1&&effects.has(target)){
        const src=effectState(target);
        effects.set(this,{...timingOptions({...effectTiming(src),composite:src.composite,iterationComposite:src.iterationComposite}),
          target:src.target,pseudo:src.pseudo,frames:effectFrames(src)});
        return;
      }
      if(arguments.length<2)throw new TypeError("Expected a target and keyframes");
      const el=target===null?null:element(target);
      const opts=timingOptions(options);
      const selector=pseudo(options?.pseudoElement);
      effects.set(this,{...opts,target:el,frames:frames(keyframes),pseudo:selector});
    }
    get target(){return effectState(this).target;}
    set target(value){
      const s=effectState(this),target=value===null?null:element(value);
      if(s.target!==target)editEffect(s,{target});
    }
    get pseudoElement(){return effectState(this).pseudo??null;}
    set pseudoElement(value){editEffect(effectState(this),{pseudo:pseudo(value)});}
    get composite(){return effectState(this).composite??"replace";}
    set composite(value){
      const v=String(value);
      if(["replace","add","accumulate"].includes(v))editEffect(effectState(this),{composite:v});
    }
    get iterationComposite(){return effectState(this).iterationComposite??"replace";}
    set iterationComposite(value){
      const v=String(value);
      if(["replace","accumulate"].includes(v))editEffect(effectState(this),{iterationComposite:v});
    }
    getKeyframes(){return effectFrames(effectState(this));}
    setKeyframes(input){editEffect(effectState(this),{frames:frames(input)});}
    get [Symbol.toStringTag](){return "KeyframeEffect";}
  }
  class Animation extends EventTarget {
    constructor(key=null,s=timeline){
      super();
      if(key===token){
        s.owner=this;s.idle=false;
        s.effect=new KeyframeEffect(token,s);
        states.set(this,s);
      }else{
        if(new.target!==Animation && (new.target===CSSAnimation||new.target===CSSTransition))
          throw new TypeError("Illegal constructor");
        if(s!==null&&!timelines.has(s))throw new TypeError("Expected an animation timeline");
        const data={...timingOptions(null),owner:this,idle:true,hold:null,start:0,
          driver:s,driven:!!timelines.get(s)?.axis,effect:null,slot:null,target:null,
          transition:false,serial:null,percent:null,frozen:null,offset:0};
        states.set(this,data);
        setEffect(this,key);
      }
      this.id="";
    }
    get effect(){return state(this).effect;}
    set effect(value){setEffect(this,value);}
    get timeline(){const s=state(this);return s.driver===undefined?timeline:s.driver;}
    set timeline(value){
      const s=state(this);
      if(value===this.timeline)return;
      if(value!==null&&!timelines.has(value))throw new TypeError("Expected an animation timeline");
      if(s.transition)throw new DOMException("Cannot change a CSS transition timeline","NotSupportedError");
      const before=this.currentTime;
      const time=s.driven&&before!=null?before.value*limit(s)/100:before;
      attach(this,value);
      if(!s.driven&&!s.idle)send(this,time??0,value===null,true);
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
      return s.hold??(this.timeline===null?null:Math.min(limit(s),clock()-s.start));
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
      send(this,Number(value),s.idle||s.hold!==null||this.timeline===null);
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
      if(s.driven){if(s.idle){s.idle=false;attach(this,s.driver);}s.frozen=this.currentTime?.value??0;sampleOne(this,true);return;}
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
      } else if(serial!==null)state(handle).slot=slot;
      else Object.assign(state(handle),data);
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
  const reserved=new Set(["offset","easing","composite","computedOffset"]);
  const fixedProperties=new Set(["float","direction","unicodeBidi","writingMode","textOrientation",
    "textCombineUpright","contain","willChange","animation","transition"]);
  function propertyName(key){
    if(key.startsWith("--"))return key;
    if(key==="cssFloat")return "float";
    if(key==="cssOffset")return "offset";
    if(!/^[a-z][A-Za-z0-9]*$/.test(key) || reserved.has(key) || fixedProperties.has(key) ||
        /^(?:transition|animation)[A-Z]/.test(key))return null;
    const name=key.replace(/[A-Z]/g,c=>"-"+c.toLowerCase());
    return CSS.supports(name,"initial")?name:null;
  }
  function readOffset(value){
    if(value==null)return null;
    if(typeof value==="number")return value;
    const text=String(value).trim();
    if(/^from$/i.test(text))return 0;
    if(/^to$/i.test(text))return 1;
    // The result of a top-level CSS calculation cannot expose NaN.
    if(/^calc\(\s*nan\s*\)$/i.test(text))return 0;
    try{
      const n=CSSNumericValue.parse(text);
      const v=text.includes("%")?n.to("percent").value/100:n.to("number").value;
      if(Number.isFinite(v))return v;
    }catch{}
    throw new TypeError("Invalid keyframe offset");
  }
  function normalizedEasing(style,value){
    const text=String(value);
    style.removeProperty("animation-timing-function");
    style.setProperty("animation-timing-function",text);
    const easing=style.getPropertyValue("animation-timing-function");
    if(!easing||/^(?:inherit|initial|unset|revert|revert-layer)$/i.test(easing)||
       /(?:var|env|attr)\(/i.test(easing))throw new TypeError("Invalid keyframe easing");
    // Only a single easing function is valid. Commas in functions are permitted.
    let depth=0;
    for(let i=0;i<easing.length;++i){
      if(easing[i]==="(")depth++;
      else if(easing[i]===")")depth--;
      else if(!depth&&easing[i]===",")throw new TypeError("Expected one easing function");
    }
    return easing;
  }
  // The Servo declaration parser drops calc-size(), path-based floats,
  // and system fonts. Retain their endpoints for live CSSOM sampling.
  const dimension=/^(?:min-|max-)?(?:width|height|inline-size|block-size)$/;
  const intrinsic=/^(?:auto|stretch|fit-content|min-content|max-content)$/;
  const systemFont=/^(?:caption|icon|menu|message-box|small-caption|status-bar)$/i;
  const fontPart=/^(?:font-(?:style|weight|variant|stretch|size|family)|line-height)$/;
  const roundedPolygon=/^polygon\(round\s+(\d+(?:\.\d+)?px)\s*,\s*/i;
  const shapeFunction=/\b(?:shape|path)\(/i;
  const decl=CSSStyleDeclaration.prototype;
  const get=decl.getPropertyValue,set=decl.setProperty,remove=decl.removeProperty;
  const computed=window.getComputedStyle,supports=CSS.supports;
  const specified=new WeakMap(),resolved=new WeakMap(),transitions=new WeakMap();
  const scriptEffects=new WeakMap(),cssStarts=new WeakMap();
  const number=n=>String(Math.round(n*1e6)/1e6);
  const mix=(a,b,t)=>a+(b-a)*t;

  // Linear combinations of px, percentages and the intrinsic size. Nested
  // bases are substituted once, with an expansion budget for interpolation.
  function parseSize(text){
    const tokens=text.toLowerCase().match(/calc-size|[a-z]+(?:-[a-z]+)*|(?:\d*\.)?\d+(?:e[+-]?\d+)?(?:px|%)?|\S/g)||[];
    let i=0;
    function scale(a,n){
      if(!Number.isFinite(n))throw 0;
      if(typeof a==="number")return a*n;
      return {...a,px:a.px*n,pct:a.pct*n,k:a.k*n};
    }
    function sum(a,b){
      if(typeof a!==typeof b)throw 0;
      if(typeof a==="number")return a+b;
      return {px:a.px+b.px,pct:a.pct+b.pct,k:a.k+b.k,percent:a.percent||b.percent};
    }
    function expr(basis,depth,precedence=0){
      if(depth>80)throw 0;
      let token=tokens[i++],a;
      if(token==="("||token==="calc"&&tokens[i++]==="("){
        a=expr(basis,depth+1);
        if(tokens[i++]!==")")throw 0;
      }else if(token==="size"&&basis){
        a={px:0,pct:0,k:1};
      }else if(token==="-"||token==="+"){
        a=scale(expr(basis,depth+1,3),token==="-"?-1:1);
      }else if(/^[\d.]/.test(token)){
        const n=parseFloat(token);
        a=token.endsWith("px")?{px:n,pct:0,k:0}:token.endsWith("%")?
          {px:0,pct:n,k:0,percent:true}:n;
      }else throw 0;
      while(i<tokens.length){
        const op=tokens[i],rank=op==="*"||op==="/"?2:op==="+"||op==="-"?1:0;
        if(rank<=precedence)break;
        i++;
        const b=expr(basis,depth+1,rank);
        if(rank===1)a=sum(a,scale(b,op==="+"?1:-1));
        else if(typeof b==="number")a=scale(a,op==="*"?b:1/b);
        else if(typeof a==="number"&&op==="*")a=scale(b,a);
        else throw 0;
      }
      return a;
    }
    function parse(depth){
      if(depth>64)throw 0;
      if(tokens[i]==="calc-size"){
        i++;
        if(tokens[i++]!=="(")throw 0;
        const allow=tokens[i]!=="any",base=parse(depth+1);
        if(tokens[i++]!==",")throw 0;
        const start=i,calc=expr(allow,0);
        if(typeof calc!=="object"||tokens[i++]!==")")throw 0;
        const times=tokens.slice(start,i).filter(t=>t==="size").length;
        return {...sum(calc,scale(base,calc.k)),k:base.k*calc.k,key:base.key,
          explicit:true,cost:(base.cost||1)*Math.max(1,times)};
      }
      if(intrinsic.test(tokens[i])||tokens[i]==="any"){
        const key=tokens[i++];
        return {key,px:0,pct:0,k:key==="any"?0:1};
      }
      const v=expr(false,0);
      if(v===0&&!depth)return {key:"any",px:0,pct:0,k:0};
      if(typeof v!=="object")throw 0;
      return {...v,key:depth&&v.percent?"percent":"any"};
    }
    try{
      const result=parse(0);
      if(i===tokens.length&&[result.px,result.pct,result.k].every(Number.isFinite))return result;
    }catch{}
    return null;
  }
  function extra(name,text){
    if(dimension.test(name)&&/^calc-size\(/i.test(text))return !!parseSize(text);
    if(name==="interpolate-size")return /^(numeric-only|allow-keywords|inherit|initial|unset)$/i.test(text);
    if(name==="font")return systemFont.test(text);
    if(name==="shape-outside"&&roundedPolygon.test(text))
      return supports.call(CSS,name,text.replace(roundedPolygon,"polygon("));
    return name==="shape-outside"&&shapeFunction.test(text)&&
      !/\b(view|fill|stroke)-box\b/.test(text)&&supports.call(CSS,"clip-path",text);
  }

  function easingValue(value,t){
    if(value==="linear")return t;
    if(value==="step-start")return 1;
    if(value==="step-end")return t===1?1:0;
    if(value.startsWith("steps(")){
      const count=parseInt(value.slice(6),10);
      return Math.min(1,(Math.floor(t*count)+(value.includes("start")?1:0))/count);
    }
    const presets={ease:[.25,.1,.25,1],"ease-in":[.42,0,1,1],"ease-out":[0,0,.58,1],"ease-in-out":[.42,0,.58,1]};
    const args=presets[value]||(value.startsWith("cubic-bezier(")&&value.slice(13,-1).split(",").map(Number));
    if(!args)return t;
    const curve=(a,b,x)=>3*x*(1-x)*((1-x)*a+x*b)+x*x*x;
    let lo=0,hi=1;
    for(let i=0;i<30;i++){
      const mid=(lo+hi)/2;
      if(curve(args[0],args[2],mid)<t)lo=mid;else hi=mid;
    }
    return Math.round(curve(args[1],args[3],(lo+hi)/2)*1e6)/1e6;
  }
  function ms(text){return parseFloat(text)*(text.endsWith("ms")?1:1000)}
  function inline(style,name){return specified.get(style)?.get(name)??get.call(style,name)}
  function declaration(text,name){
    return new RegExp("(?:^|;)\\s*"+name+"\\s*:\\s*([^;}]+)","i").exec(text)?.[1].trim();
  }
  function author(el,name,base=false){
    if(!el)return "";
    const value=inline(el.style,name);
    if(!base&&value)return value;
    let found="";
    for(const sheet of el.ownerDocument.querySelectorAll("style")){
      if(sheet.disabled)continue;
      const text=sheet.textContent.split("@keyframes",1)[0];
      if(!text.includes(name))continue;
      for(const rule of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)){
        const prop=declaration(rule[2],name);
        if(!prop)continue;
        const selector=rule[1].trim();
        if(/^(?:from|to|[\d.]+%)$/i.test(selector))continue;
        try{if(el.matches(selector))found=prop}catch{}
      }
    }
    return found;
  }
  function interpolateSize(el){
    for(let node=el;node;node=node.parentElement){
      const value=author(node,"interpolate-size");
      if(value&&value!=="inherit"&&value!=="unset")return value==="allow-keywords";
    }
    return false;
  }
  function cssEndpoints(el,name){
    const id=el.style.animationName;
    if(!id||id==="none"||!/^[-\w]+$/.test(id))return;
    const pattern=new RegExp("@keyframes\\s+"+id+"\\s*\\{((?:[^{}]|\\{[^{}]*\\})*)\\}","i");
    for(const sheet of Array.from(el.ownerDocument.querySelectorAll("style")).reverse()){
      if(sheet.disabled)continue;
      const text=sheet.textContent;
      const index=text.lastIndexOf("@keyframes "+id+" ");
      const rule=pattern.exec(index<0?text:text.slice(index));
      if(!rule)continue;
      const pair=[{},{}];
      for(const item of rule[1].matchAll(/(from|to|0%|100%)\s*\{([^}]*)\}/gi)){
        pair[/^(to|100%)$/i.test(item[1])?1:0]={
          value:declaration(item[2],name),composite:declaration(item[2],"animation-composition")
        };
      }
      if(!pair.some(f=>f.value))return;
      let start=cssStarts.get(el);
      if(start?.id!==id){start={id,time:clock()};cssStarts.set(el,start)}
      return timed(el.style,"animation",start.time,pair);
    }
  }
  function timed(style,kind,time,pair){
    const duration=ms(style[kind+"Duration"]||"0s");
    if(!(duration>0))return;
    const elapsed=clock()-time-ms(style[kind+"Delay"]||"0s");
    if(elapsed>=duration&&!/^(both|forwards)$/.test(style.animationFillMode))return;
    if(kind==="animation"&&elapsed<0&&!/^(both|backwards)$/.test(style.animationFillMode))return;
    const t=Math.max(0,Math.min(1,elapsed/duration));
    return {pair,t:easingValue(style[kind+"TimingFunction"]||"ease",t),
      transition:kind==="transition",instant:kind==="transition"&&style.transitionBehavior!=="allow-discrete"};
  }
  function endpoints(el,name){
    const active=scriptEffects.get(el);
    if(active){
      const key=name.replace(/-([a-z])/g,(_,c)=>c.toUpperCase());
      for(const s of active){
        if(s.idle||s.target!==el)continue;
        const frames=s.frames.filter(f=>f[key]!=null);
        if(!frames.length)continue;
        const progress=computedTiming(s).progress;
        if(progress===null)continue;
        const t=easingValue(s.easing,progress);
        if(frames[0].computedOffset>0)frames.unshift({computedOffset:0});
        if(frames[frames.length-1].computedOffset<1)frames.push({computedOffset:1});
        let i=1;
        while(i<frames.length-1&&frames[i].computedOffset<t)i++;
        const a=frames[i-1],b=frames[i];
        if(!b)continue;
        const p=(t-a.computedOffset)/(b.computedOffset-a.computedOffset||1);
        return {pair:[a,b].map(f=>({value:f[key],composite:f.composite==="auto"?s.composite:f.composite})),
          t:a.easing&&p>=0&&p<=1?easingValue(a.easing,p):p};
      }
    }
    const style=el.style,transition=transitions.get(style)?.get(name);
    if(transition){
      const result=timed(style,"transition",transition.time,transition.pair);
      if(result)return result;
    }
    return cssEndpoints(el,name);
  }
  function dimensions(el,name,effect){
    const minmax=/^(min|max)-/.test(name),initial=name.startsWith("max-")?"none":"auto";
    const direct=specified.get(el.style)?.get(name);
    if(!effect&&!direct)return;
    const parent=el.parentElement;
    if(!parent)return;
    let base;
    function underlying(){
      if(base===undefined){
        base=author(el,name,!!effect?.transition);
        if(!base&&name.endsWith("-size")){
          const vertical=computed(el).writingMode.startsWith("vertical");
          const physical=name.replace(/(inline|block)-size$/,(_,axis)=>
            (axis==="inline")!==vertical?"width":"height");
          base=author(el,physical);
        }
        base||=initial;
      }
      return base;
    }
    function endpoint(f){
      let value=f.value||underlying();
      if(value==="inherit")value=get.call(computed(parent),name);
      if(value==="initial"||value==="unset")value=initial;
      const v=parseSize(value);
      if(v&&/^(add|accumulate)$/.test(f.composite)){
        const u=parseSize(underlying());
        if(u&&(u.key==="any"||v.key==="any"||v.key===u.key)){
          if(v.key==="any")v.key=u.key;
          v.px+=u.px;v.pct+=u.pct;v.k+=u.k;
          v.added=true;
        }
      }
      return v&&{...v,value};
    }
    const pair=effect?.pair||[{value:direct},{value:direct}];
    const [a,b]=pair.map(endpoint);
    if(!a||!b)return;
    let key=a.key==="any"?b.key:a.key;
    if(!a.explicit&&!b.explicit&&(key==="any"||!interpolateSize(el)))return;
    const compatible=(a.key===b.key||a.key==="any"||b.key==="any")&&
      (a.cost||1)+(b.cost||1)<=65536;
    let t=effect?.t??0;
    if(!compatible)t=effect?.instant||t>=.5?1:0;
    const chosen=t===1?b:a;
    if(!compatible)key=chosen.key;
    if(minmax){
      if(!effect)return direct;
      const term=(v,factor)=>{
        const n=number(v.px)+"px";
        if(!v.k)return number(v.px*factor)+"px";
        const expr=v.px?"("+n+" + size)":"size";
        return expr+" * "+number(v.k*factor);
      };
      if(!compatible)return chosen.added?
        "calc-size("+key+", "+number(chosen.px)+"px + size)":chosen.value;
      const values=[term(a,1-t),term(b,t)];
      if(a.k&&!b.k&&!a.added)values.reverse();
      return "calc-size("+key+", "+values.join(" + ")+")";
    }
    const horizontal=name==="width"||name==="inline-size"&&
      !computed(el).writingMode.startsWith("vertical")||name==="block-size"&&computed(el).writingMode.startsWith("vertical");
    const axis=horizontal?"width":"height";
    const available=parseFloat(get.call(computed(parent),axis))||0;
    const definite=horizontal||String(parent.computedStyleMap().get(axis))!=="auto";
    const auto=()=>{
      // Generated content contributes to intrinsic sizing even when the
      // principal box has an explicit size.
      const values=[];
      for(const pseudo of ["::before","::after"]){
        const st=computed(el,pseudo);
        if(st.content!=="none"&&st.content!=="normal"&&st.display!=="none")
          values.push(parseFloat(get.call(st,axis))||0);
      }
      for(const child of el.children)values.push(parseFloat(get.call(computed(child),axis))||0);
      if(!values.length)return el.textContent?parseFloat(get.call(computed(el),axis))||0:0;
      return horizontal?values.reduce((a,b)=>Math.max(a,b),0):values.reduce((a,b)=>a+b,0);
    };
    const intrinsicSize=(key==="stretch"&&definite)||(horizontal&&key==="auto")?available:auto();
    let result=mix(a.px,b.px,t)+mix(a.pct,b.pct,t)*(definite?available:0)/100+
      mix(a.k,b.k,t)*intrinsicSize;
    if(!definite&&key==="percent")result=intrinsicSize;
    return number(Math.max(0,result))+"px";
  }
  const stretches=["ultra-condensed","extra-condensed","condensed","semi-condensed","normal",
    "semi-expanded","expanded","extra-expanded","ultra-expanded"];
  function fontValue(el,name,effect){
    if(!effect?.pair.some(f=>systemFont.test(f.value)))return;
    const style=el.ownerDocument.createElement("span").style;
    const [a,b]=effect.pair.map(f=>{
      // Use the headless platform's default UI font metrics.
      if(systemFont.test(f.value))return get.call(computed(el.ownerDocument.documentElement),name);
      if(!f.value)return get.call(computed(el),name);
      set.call(style,"font",f.value);
      const v=get.call(style,name);
      if(name==="font-stretch"&&stretches.includes(v))
        return [50,62.5,75,87.5,100,112.5,125,150,200][stretches.indexOf(v)]+"%";
      return v;
    });
    const t=effect.t;
    if(/^(font-size|font-weight|font-stretch|line-height)$/.test(name)&&
      Number.isFinite(parseFloat(a))&&Number.isFinite(parseFloat(b))){
      const n=mix(parseFloat(a),parseFloat(b),t);
      if(name==="font-weight")return number(Math.max(1,Math.min(1000,n)));
      if(name==="font-size"&&n>0){
        // Computed font sizes use a nine-bit fractional significand.
        const step=2**(Math.floor(Math.log2(n))-9);
        return number(Math.round(n/step)*step)+"px";
      }
      return number(Math.max(0,n))+(name==="font-stretch"?"%":"px");
    }
    return t<.5?a:b;
  }
  // Use the shared basic-shape grammar for parsing and canonical spelling.
  function canonicalShape(el,text){
    const polygon=roundedPolygon.exec(text);
    if(polygon){
      const points=text.replace(roundedPolygon,"polygon(");
      return parseFloat(polygon[1])===0?points:text;
    }
    if(!shapeFunction.test(text))return text;
    const style=el.ownerDocument.createElement("div").style;
    set.call(style,"clip-path",text);
    return get.call(style,"clip-path")||text;
  }
  function pathCommands(value,asShape){
    const path=/^path\("([^"]+)"\)/.exec(value);
    if(!path)return value;
    const parts=path[1].match(/[A-Za-z][^A-Za-z]*/g);
    if(!parts)return value;
    const result=[];
    let x=0,y=0;
    for(const part of parts){
      const c=part[0],op=c.toUpperCase(),relative=op!==c;
      const p=part.slice(1).trim().split(/\s+/).map(Number);
      if(asShape){
        const xy=i=>p[i]+"px "+p[i+1]+"px";
        const mode=relative&&result.length?" by ":" to ";
        if(op==="Z")result.push("close");
        else if(op==="M")result.push((result.length?"move"+mode:"from ")+xy(0));
        else if(op==="L")result.push("line"+mode+xy(0));
        else if(op==="H"||op==="V")result.push(op.toLowerCase()+"line"+mode+p[0]+"px");
        else if("SQTC".includes(op))result.push(("ST".includes(op)?"smooth":"curve")+mode+
          xy(p.length-2)+(p.length>2?" with "+xy(0):"")+(p.length===6?" / "+xy(2):""));
        else return value;
      }else{
        if(op==="Z"){result.push("Z");continue}
        if(relative){
          for(let i=op==="A"?5:0;i<p.length;i++)p[i]+=op==="V"||i%2?y:x;
        }
        if(op!=="V")x=p[op==="H"?0:p.length-2];
        if(op!=="H")y=p[p.length-1];
        result.push(op+" "+p.join(" "));
      }
    }
    return (asShape?"shape("+result.join(", ")+")":'path("'+result.join(" ")+'")')+value.slice(path[0].length);
  }
  function floatValue(el,effect){
    const direct=specified.get(el.style)?.get("shape-outside");
    if(!effect)return direct?canonicalShape(el,direct):undefined;
    const [a,b]=effect.pair.map(f=>{
      let v=f.value||author(el,"shape-outside",!!effect.transition);
      if(v==="inherit")v=author(el.parentElement,"shape-outside");
      if(!v||v==="initial"||v==="unset")v="none";
      return canonicalShape(el,v);
    });
    const t=effect.t,discrete=effect.instant||t>=.5?b:a;
    if(effect.pair.some(f=>roundedPolygon.test(f.value))){
      // The optional radius defaults to zero. Additive composition requires
      // the same number of vertices, fill rule and reference box.
      const normalize=v=>v.startsWith("polygon(")&&!roundedPolygon.test(v)?
        v.replace("polygon(","polygon(round 0px, "):v;
      function combine(x,y,fx,fy){
        const re=/-?(?:\d*\.)?\d+/g;
        if(x.replace(re,"#")!==y.replace(re,"#"))return;
        const values=y.match(re);
        let i=0;
        return x.replace(re,v=>{
          const n=fx*Number(v)+fy*Number(values[i++]);
          return number(i===1?Math.max(0,n):n);
        });
      }
      const [x,y]=[a,b].map((v,i)=>{
        const value=normalize(v);
        if(!/^(add|accumulate)$/.test(effect.pair[i].composite))return value;
        return combine(normalize(inline(el.style,"shape-outside")),value,1,1)??value;
      });
      return canonicalShape(el,combine(x,y,1-t,t)??discrete);
    }
    if(!shapeFunction.test(a)&&!shapeFunction.test(b))return;
    if(!shapeFunction.test(a)||!shapeFunction.test(b))return discrete;
    const shape=a.startsWith("shape(")||b.startsWith("shape(");
    const re=/-?(?:\d*\.)?\d+(?:e[+-]?\d+)?(?:%|px|deg)?/g;
    // Arc flags interpolate as booleans, with positive ties.
    const flags=[];
    function arcFlags(value,second){
      let i=0;
      return value.replace(/\barc [^,)]+/g,arc=>{
        const bit=pattern=>Number(pattern.test(arc));
        const pair=[bit(/\bcw\b/),bit(/\blarge\b/)];
        if(!second)flags.push(pair);
        else if(flags[i])flags[i]=flags[i].map((v,j)=>mix(v,pair[j],t)>=.5);
        i++;
        return arc.replace(/ (?:large|cw)\b/g,"");
      });
    }
    const [x,y]=[a,b].map((v,i)=>arcFlags(pathCommands(v,shape).replace(/ margin-box$/,""),i));
    if(x.replace(re,"#")!==y.replace(re,"#"))return discrete;
    const values=y.match(re);
    let index=0;
    let value=x.replace(re,m=>{
      const n=values[index++],left=parseFloat(m),right=parseFloat(n);
      if(m.endsWith("%")!==n.endsWith("%")){
        const pct=m.endsWith("%")?left*(1-t):right*t;
        const px=m.endsWith("%")?right*t:left*(1-t);
        return px===0?number(pct)+"%":"calc("+number(pct)+"% "+(px<0?"- ":"+ ")+number(Math.abs(px))+"px)";
      }
      return number(mix(left,right,t))+(m.match(/(?:%|px|deg)$/)?.[0]||"");
    });
    let arcIndex=0;
    if(flags.length)value=value.replace(/\barc [^,)]+/g,arc=>{
      const [cw,large]=flags[arcIndex++];
      return arc+(cw?" cw":"")+(large?" large":"");
    });
    return canonicalShape(el,value+(/ margin-box$/.test(a)&&/ margin-box$/.test(b)?" margin-box":""));
  }
  function sample(el,name){
    if(name==="interpolate-size")return interpolateSize(el)?"allow-keywords":"numeric-only";
    if(fontPart.test(name))return fontValue(el,name,endpoints(el,"font"));
    if(dimension.test(name))return dimensions(el,name,endpoints(el,name));
    if(name==="shape-outside")return floatValue(el,endpoints(el,name));
  }
  CSS.supports=function supportsProperty(property,value){
    if(supports.apply(this,arguments))return true;
    return arguments.length===2&&extra(String(property).toLowerCase(),String(value).trim());
  };
  decl.setProperty=function setProperty(property,value,priority=""){
    const name=String(property).toLowerCase();
    if(!dimension.test(name)&&!["shape-outside","interpolate-size","font"].includes(name))
      return set.apply(this,arguments);
    const text=value==null?"":String(value).trim();
    const fallback=extra(name,text);
    if(!fallback&&text&&!supports.call(CSS,name,text))return set.apply(this,arguments);
    if(priority&&!/^important$/i.test(priority))return;
    const from=inline(this,name);
    if(fallback){
      if(!specified.has(this))specified.set(this,new Map());
      specified.get(this).set(name,text);
      if(name==="font")set.call(this,name,"16px serif",priority);
      else remove.call(this,name);
    }else{
      specified.get(this)?.delete(name);
      set.apply(this,arguments);
    }
    const props=this.transitionProperty;
    if(this.transitionDuration&&(props==="all"||props===name||!props)&&name!=="interpolate-size"){
      if(!transitions.has(this))transitions.set(this,new Map());
      transitions.get(this).set(name,{time:clock(),pair:[{value:from},{value:text}]});
    }
  };
  decl.removeProperty=function removeProperty(property){
    const name=String(property).toLowerCase(),old=specified.get(this)?.get(name);
    specified.get(this)?.delete(name);
    transitions.get(this)?.delete(name);
    const result=remove.call(this,property);
    return old??result;
  };
  window.getComputedStyle=function getComputedStyle(element,pseudo=null){
    const style=computed.apply(this,arguments);
    if(!pseudo&&style)resolved.set(style,element);
    return style;
  };
  decl.getPropertyValue=function getPropertyValue(property){
    const name=String(property).toLowerCase(),el=resolved.get(this);
    const result=el?sample(el,name):specified.get(this)?.get(name);
    const value=result??get.call(this,property);
    if(el&&name==="shape-outside"&&value.startsWith("inset(")){
      // Native rect()/xywh() conversion can leave redundant inset sides.
      return value.replace(/^inset\(([^()]+)\)/,(_,sides)=>{
        const parts=sides.split(" round "),s=parts[0].split(" ");
        if(s.length===4&&s[1]===s[3])s.pop();
        if(s.length===3&&s[0]===s[2])s.pop();
        if(s.length===2&&s[0]===s[1])s.pop();
        parts[0]=s.join(" ");
        return "inset("+parts.join(" round ")+")";
      });
    }
    return value;
  };
  const cssText=Object.getOwnPropertyDescriptor(decl,"cssText");
  Object.defineProperty(decl,"cssText",{...cssText,set(value){
    cssText.set.call(this,value);
    specified.delete(this);
    transitions.delete(this);
  }});
  // Keep IDL property reads and assignments on the same sampling path.
  for(const name of ["interpolate-size","shape-outside","font","font-size","font-style",
      "font-weight","font-stretch","font-variant","font-family","line-height",
      ...["","max-","min-"].flatMap(prefix=>["width","height","block-size","inline-size"].map(axis=>prefix+axis))]){
    const key=name.replace(/-([a-z])/g,(_,c)=>c.toUpperCase());
    if(Object.hasOwn(CSSStyleProperties.prototype,key))continue;
    Object.defineProperty(CSSStyleProperties.prototype,key,{
      configurable:true,enumerable:true,
      get(){return decl.getPropertyValue.call(this,name)},
      set(value){decl.setProperty.call(this,name,value)}
    });
  }
  function propertyValue(style,name,value){
    const text=String(value);
    if(extra(name,text))return text;
    specified.delete(style);
    style.cssText="";
    style.setProperty(name,text);
    const css=style.getPropertyValue(name);
    return css||undefined;
  }
  function compositeMode(value){
    if(value===undefined)return "auto";
    const name=String(value);
    if(!["auto","replace","add","accumulate"].includes(name))throw new TypeError("Invalid keyframe composite");
    return name;
  }
  function sequenceOf(value){
    return value!=null&&typeof value==="object"&&typeof value[Symbol.iterator]==="function"?
      Array.from(value):[value];
  }
  function frames(input){
    if(input==null)return [];
    if(Object(input)!==input)throw new TypeError("Expected keyframes");
    const style=document.createElement("div").style;
    let records=[];
    const iterator=input[Symbol.iterator];
    if(iterator!=null){
      if(typeof iterator!=="function")throw new TypeError("Expected a keyframe iterator");
      // Get the iterator once. Each frame's dictionary values precede its
      // sorted, own enumerable property values. Unknown names are never read.
      const values={[Symbol.iterator](){return iterator.call(input);}};
      for(const entry of values){
        const obj=dictionary(entry);
        const composite=compositeMode(obj.composite),easing=obj.easing,offset=obj.offset;
        const r={composite,easing:easing===undefined?"linear":String(easing),offset:readOffset(offset)};
        for(const key of Object.keys(obj).sort()){
          const name=propertyName(key);
          if(name===null)continue;
          const value=propertyValue(style,name,obj[key]);
          if(value!==undefined)r[key]=value;
        }
        records.push(r);
      }
    }else{
      const composites=sequenceOf(input.composite).map(compositeMode);
      const easingValue=input.easing;
      const easings=sequenceOf(easingValue===undefined?"linear":easingValue).map(String);
      const offsets=sequenceOf(input.offset).map(readOffset);
      const grouped=new Map();
      for(const key of Object.keys(input).sort()){
        const name=propertyName(key);
        if(name===null)continue;
        const values=sequenceOf(input[key]);
        for(let i=0;i<values.length;i++){
          const offset=values.length===1?1:i/(values.length-1);
          if(!grouped.has(offset))grouped.set(offset,{});
          const css=propertyValue(style,name,values[i]);
          if(css!==undefined)grouped.get(offset)[key]=css;
        }
      }
      const values=[...grouped.keys()].sort((a,b)=>a-b);
      const hasExplicitOffset=offsets.some(v=>v!==null);
      records=values.map((x,i)=>{
        const r=grouped.get(x);
        r.offset=offsets[i]??null;
        // Once supplied, explicit offsets determine the gaps. Without
        // them retain the positions used to merge different list lengths.
        r.computedOffset=hasExplicitOffset?r.offset:x;
        r.easing=easings.length?easings[i%easings.length]:"linear";
        r.composite=composites.length?composites[i%composites.length]:"auto";
        return r;
      });
      for(let i=records.length;i<easings.length;i++) normalizedEasing(style,easings[i]);
    }
    let previous=0;
    for(const r of records){
      if(r.offset!==null){
        if(!Number.isFinite(r.offset)||r.offset<previous||r.offset>1)
          throw new TypeError("Keyframes require nondecreasing offsets in [0,1]");
        previous=r.offset;
      }
      if(r.offset!==null||r.computedOffset===undefined)r.computedOffset=r.offset;
      r.easing=normalizedEasing(style,r.easing);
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
  // Replace script effects in the renderer without writing inline styles.
  // A disconnected target still has a script timing model and no paint slot.
  function unmount(s){
    scriptEffects.get(s.target)?.delete(s);
    if(s.target && s.slot!=null){
      update(s.target,s.slot,!!s.transition,null,false,false);
      if(s.serial!=null){
        targets.get(s.target)?.delete("script/"+s.serial);
        keyframes.get(s.target)?.delete(s.serial);
      }
    }
    s.slot=null;
  }
  function renderEffect(s){
    const target=s.target;
    if(!s.effect||!target?.isConnected||s.pseudo||!s.frames)return;
    if(s.frames.some(frame=>Object.keys(frame).some(k=>/^(?:shapeOutside|font|width|height|inlineSize|blockSize|(?:max|min)(?:Width|Height|BlockSize|InlineSize))$/.test(k)))){
      if(!scriptEffects.has(target))scriptEffects.set(target,new Set());
      scriptEffects.get(target).add(s);
    }
    const items=s.frames,{duration,delay,direction,composite,iterations,fill,easing,iterationComposite}=s;
    const style=target.ownerDocument.createElement("div").style;
    const blocks=items.map(r=>{
      style.cssText="";
      for(const k of Object.keys(r)) {
        if(reserved.has(k))continue;
        const name=propertyName(k);
        if(name===null)continue;
        let value=String(r[k]);
        // Send used lengths to the renderer as well, preserving the original
        // specified value in getKeyframes() for future resampling.
        if(dimension.test(name)&&!/^m(in|ax)-/.test(name)&&
           (value.startsWith("calc-size(")||intrinsic.test(value)&&interpolateSize(target))){
          const frame={value};
          value=dimensions(target,name,{pair:[frame,frame],t:0})??value;
        }
        style.setProperty(name,value);
      }
      if(r.easing!=="linear")style.setProperty("animation-timing-function",r.easing);
      if(r.composite!=="auto")style.setProperty("animation-composition",r.composite);
      return [r.computedOffset,style.cssText];
    });
    style.cssText="";
    // CSS timing stores seconds in a finite float. The script timing
    // model retains infinity and its finish() guard.
    const renderDuration=Number.isFinite(duration)?duration:1e35;
    for(const [name,value] of [["duration",renderDuration+"ms"],["delay",delay+"ms"],["direction",direction],
        ["composition",composite],["iteration-count",iterations===Infinity?"infinite":String(iterations)],
        ["fill-mode",fill==="auto"?"none":fill],["timing-function",easing]]) {
      style.setProperty("animation-"+name,value);
    }
    const serial=s.serial??++sequence;
    if(!create(target,serial,blocks,style.cssText,iterationComposite==="accumulate"))return;
    const row=read().find(row=>row[0]===target&&row[12]===serial);
    if(!row)return;
    s.serial=serial;s.slot=row[1];s.transition=false;
    if(!targets.has(target))targets.set(target,new Map());
    targets.get(target).set("script/"+serial,s.owner);
    if(!keyframes.has(target))keyframes.set(target,new Map());
    keyframes.get(target).set(serial,{frames:items,serial,easing,duration,iterations,
      fill,delay,direction,composite,iterationComposite,autoDuration:s.autoDuration});
  }
  function editEffect(s,options){
    const active=s.owner&&!s.idle;
    const time=active?s.owner.currentTime:null;
    if(active){
      if(!s.frames)s.frames=effectFrames(s);
      unmount(s);
    }
    Object.assign(s,options);
    if(active){
      renderEffect(s);
      if(s.driven)sampleOne(s.owner,true);
      else if(time!=null)send(s.owner,time,s.hold!==null,true);
    }
  }
  function setEffect(a,e){
    if(e!==null&&!effects.has(e))throw new TypeError("An AnimationEffect is required");
    const s=state(a);
    if(s.effect===e)return;
    const info=e?effectState(e):null;
    if(info?.owner&&info.owner!==a)setEffect(info.owner,null);
    const src=e?effectState(e):null;
    const current=a.currentTime;
    if(s.effect){
      const copy={...s,owner:null,effect:null,frames:effectFrames(s)};
      delete copy.reference;delete copy.driver;delete copy.ready;delete copy.finished;
      copy.driven=false;copy.slot=null;copy.serial=null;
      effects.set(s.effect,copy);
      unmount(s);
    }
    Object.assign(s,src?timingOptions({...effectTiming(src),composite:src.composite,
      iterationComposite:src.iterationComposite},s.driven):timingOptions(null));
    Object.assign(s,{target:src?.target??null,frames:src?effectFrames(src):[],pseudo:src?.pseudo??null,
      effect:e,serial:null,transition:false,slot:null});
    if(e){
      effects.set(e,s);
      if(!s.idle){
        renderEffect(s);
        if(s.driven)sampleOne(a,true);
        else if(current!=null)send(a,current,s.hold!==null,true);
      }
    }
  }
  function animate(input,options={}) {
    const target=element(this);
    const opts=typeof options==="number"?{duration:options}:dictionary(options);
    const driver=opts.timeline===undefined?timeline:opts.timeline;
    const effect=new KeyframeEffect(target,input,opts);
    const animation=new Animation(effect,driver);
    animation.id=String(opts.id??"");
    animation.play();
    return animation;
  }
  for(const type of [AnimationTimeline,DocumentTimeline,ScrollTimeline,ViewTimeline,
                     AnimationEffect,KeyframeEffect,Animation,CSSAnimation,CSSTransition]){
    for(const name of Object.getOwnPropertyNames(type.prototype))
      if(name!=="constructor")Object.defineProperty(type.prototype,name,{enumerable:true});
  }
  return {AnimationTimeline,DocumentTimeline,ScrollTimeline,ViewTimeline,AnimationEffect,KeyframeEffect,
    Animation,CSSAnimation,CSSTransition,AnimationEvent,TransitionEvent,timeline,list,animate};
}
