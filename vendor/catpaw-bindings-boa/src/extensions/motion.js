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
  function propertyValue(style,name,value){
    const text=String(value);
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
    const items=s.frames,{duration,delay,direction,composite,iterations,fill,easing,iterationComposite}=s;
    const style=target.ownerDocument.createElement("div").style;
    const blocks=items.map(r=>{
      style.cssText="";
      for(const k of Object.keys(r)) {
        if(reserved.has(k))continue;
        const name=propertyName(k);
        if(name!==null)style.setProperty(name,String(r[k]));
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
