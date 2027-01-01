// Offline, planar Web Audio. Buffers own samples. Node and parameter
// connections stay in this realm. The native renderer only sees a
// validated channel operation and disjoint buffers.
(process => {
  "use strict";
  const buffers = new WeakMap(), params = new WeakMap(), nodes = new WeakMap();
  const contexts = new WeakMap(), completed = new WeakMap();
  const internal = Symbol(), Float = Float32Array, json = JSON.stringify;
  const abs = Math.abs, max = Math.max, min = Math.min, f32 = Math.fround;
  const MAX = 3.4028234663852886e38, MIN_RATE = 3000, MAX_RATE = 768000;
  const fail = name => { throw new DOMException(name, name); };
  const bad = () => { throw new TypeError("Invalid Web Audio argument"); };
  const get = (map, key) => map.get(key) || bad();
  const number = v => { const n = +v; return Number.isFinite(n) ? n : bad(); };
  const float = v => number(f32(number(v)));
  const positive = v => { const n=number(v); if (n<0) throw new RangeError(); return n; };
  const integer = v => (v >>> 0);
  const required = (value, def) => value===undefined ? (def===undefined ? bad() : def) : value;
  const options = v => v==null ? {} : typeof v==="object" || typeof v==="function" ? v : bad();
  const clamp = (x,l,h) => min(max(x,l),h);
  const checkSize = (n, length, rate) => {
    if (n<1 || n>32 || length<1 || rate<MIN_RATE || rate>MAX_RATE) fail("NotSupportedError");
    if (length*n > 16777216) fail("QuotaExceededError");
  };
  function handler(proto, name) {
    const slots = new WeakMap();
    const check = self => {
      if(!proto.isPrototypeOf(self)||!(contexts.has(self)||nodes.has(self)))bad();
    };
    Object.defineProperty(proto,"on"+name,{
      configurable:true, enumerable:true,
      get(){check(this);return slots.get(this) || null;},
      set(value){
        check(this);
        const old = slots.get(this);
        if(old)this.removeEventListener(name,old);
        if(typeof value==="function"){
          slots.set(this,value); this.addEventListener(name,value);
        }else slots.delete(this);
      }
    });
  }
  const originalTag=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Float.prototype),Symbol.toStringTag).get;
  const array = v => {
    if(originalTag.call(v)!=="Float32Array" || v.buffer.detached) bad();
    return v;
  };
  function channel(b,index,writable=false) {
    if(index>=b.data.length)fail("IndexSizeError");
    if(writable && b.shared[index]){
      b.data[index]=b.data[index].slice();
      b.shared[index]=false;
    }
    return b.data[index];
  }
  function acquire(buffer){
    const b=get(buffers,buffer);
    if(b.data.some(a=>!a.byteLength))return [];
    // Preserve the snapshots already being played, and detach old views
    // when the source acquires the content.
    return b.data.map((a,i)=>{
      if(b.shared[i])return a;
      b.shared[i]=true;
      return b.data[i]=new Float(a.buffer.transfer());
    });
  }
  class AudioBuffer {
    constructor(init){
      const cfg=options(init);
      const length=integer(required(cfg.length)), count=integer(required(cfg.numberOfChannels,1));
      const rate=float(required(cfg.sampleRate));
      checkSize(count,length,rate);
      buffers.set(this,{length,rate,shared:[],data:Array.from({length:count},()=>new Float(length))});
    }
    get sampleRate(){return get(buffers,this).rate;}
    get length(){return get(buffers,this).length;}
    get duration(){const b=get(buffers,this);return b.length/b.rate;}
    get numberOfChannels(){return get(buffers,this).data.length;}
    getChannelData(channelNumber){
      if(!arguments.length)bad();
      return channel(get(buffers,this),integer(channelNumber),true);
    }
    copyFromChannel(destination,channelNumber,offset=0){
      const b=get(buffers,this), out=array(destination), i=integer(required(channelNumber)), at=integer(offset);
      const data=channel(b,i);
      if(at<data.length) out.set(data.subarray(at,at+out.length));
    }
    copyToChannel(source,channelNumber,offset=0){
      const b=get(buffers,this), src=array(source), i=integer(required(channelNumber)), at=integer(offset);
      const data=channel(b,i,true);
      if(at<data.length) data.set(src.subarray(0,data.length-at),at);
    }
  }

  function paramSpec(p) {
    return {op:"param",rate:p.ctx.sampleRate,default:p.def,min:p.lo,max:p.hi,
      initial:p.initial,events:p.events,control:p.rate==="k-rate"};
  }
  function paramAt(p,t) {
    const sample=new Float(1);
    process(json({...paramSpec(p),at:t}),sample.buffer);
    return sample[0];
  }
  function schedule(owner,change){
    const p=get(params,owner),events=p.events;
    if(events.length>=8192)fail("QuotaExceededError");
    change.t=max(change.t,p.ctx.currentTime);
    let points=change.curve?.length||0;
    for(const e of events){
      points+=e.curve?.length||0;
      if(e.k==="curve" && change.t>=e.t && change.t<(e.stop??e.t+e.d))fail("NotSupportedError");
      if(change.k==="curve" && e.t>change.t && e.t<change.t+change.d)fail("NotSupportedError");
    }
    if(points>32768)fail("QuotaExceededError");
    let i=events.length;
    while(i>0 && events[i-1].t>change.t)i--;
    events.splice(i,0,change);
    return owner;
  }
  function cancel(owner,time,hold) {
    const p=get(params,owner), t=max(positive(time),p.ctx.currentTime);
    const v=hold ? paramAt(p,t) : 0;
    const index=p.events.findIndex(e=>e.t>=t);
    const after=index<0 ? null : p.events[index];
    if(index>=0)p.events.length=index;
    const prior=p.events.at(-1);
    if(prior && prior.k==="curve" && prior.t+prior.d>t){
      if(hold){
        // Retain the original interpolation rate until the held value.
        prior.stop=t;
      }else p.events.pop();
    }
    if(hold) {
      const k=after && (after.k==="lin"||after.k==="exp") ? after.k : "set";
      p.events.push({k,t,v});
    }
    return owner;
  }
  class AudioParam {
    constructor(token=undefined,ctx,def,lo,hi,fixed,initial){
      if(token!==internal)bad();
      const value=clamp(float(initial),lo,hi);
      params.set(this,{ctx,def,lo,hi,initial:value,fixed,rate:fixed?"k-rate":"a-rate",events:[],incoming:[]});
    }
    get value(){
      const p=get(params,this);
      return p.events.length ? paramAt(p,p.ctx.currentTime) : p.initial;
    }
    set value(v){this.setValueAtTime(float(v),get(params,this).ctx.currentTime);}
    get defaultValue(){return get(params,this).def;}
    get minValue(){return get(params,this).lo;}
    get maxValue(){return get(params,this).hi;}
    get automationRate(){return get(params,this).rate;}
    set automationRate(v){
      const p=get(params,this); v=String(v);
      if(v!=="k-rate"&&v!=="a-rate")return;
      if(p.fixed && v!=="k-rate")fail("InvalidStateError");
      p.rate=v;
    }
    setValueAtTime(value,startTime){return schedule(this,{k:"set",v:float(value),t:positive(startTime)});}
    linearRampToValueAtTime(value,endTime){return schedule(this,{k:"lin",v:float(value),t:positive(endTime)});}
    exponentialRampToValueAtTime(value,endTime){
      const v=float(value),t=positive(endTime);
      if(v===0)throw new RangeError();
      return schedule(this,{k:"exp",v,t});
    }
    setTargetAtTime(target,startTime,timeConstant){
      const v=float(target),t=positive(startTime),d=float(timeConstant);
      if(d<0)throw new RangeError();
      return schedule(this,{k:"target",v,t,d});
    }
    setValueCurveAtTime(values,startTime,duration){
      if(values==null || typeof values[Symbol.iterator]!=="function")bad();
      const curve=[];
      for(const value of values){
        if(curve.length===32768)fail("QuotaExceededError");
        curve.push(float(value));
      }
      const t=positive(startTime),d=positive(duration);
      if(curve.length<2)fail("InvalidStateError");
      if(!d)throw new RangeError();
      return schedule(this,{k:"curve",curve,t,d});
    }
    cancelScheduledValues(time){return cancel(this,time,false);}
    cancelAndHoldAtTime(time){return cancel(this,time,true);}
  }


  const parameter=(ctx,def,value=def,lo=-MAX,hi=MAX,fixed=false)=>
    new AudioParam(internal,ctx,f32(def),f32(lo),f32(hi),fixed,value);
  function port(n, index, output){
    const i=integer(index);
    if(i>=(output?n.outputs:n.inputs))fail("IndexSizeError");
    return i;
  }
  function linkTo(object) {
    const node=nodes.get(object);
    if(node)return node;
    return get(params,object);
  }
  const modes=["max","clamped-max","explicit"];
  const interpretations=["speakers","discrete"];
  function enumValue(v,allowed) {
    const name=String(v);
    return allowed.includes(name)?name:bad();
  }
  function checkNode(node) {
    if(node.count<1||node.count>32)fail("NotSupportedError");
    if(node.kind==="pan" && (node.count>2||node.mode==="max"))fail("NotSupportedError");
    if(node.kind==="merge" && (node.count!==1||node.mode!=="explicit"))fail("InvalidStateError");
    if(node.kind==="split" &&
       (node.count!==node.outputs||node.mode!=="explicit"||node.interpretation!=="discrete"))
      fail("InvalidStateError");
  }
  class AudioNode extends EventTarget {
    constructor(token=undefined,ctx,kind,inputs,outputs,opt,defCount=2,defMode="max",defInterpretation="speakers"){
      super();
      if(token!==internal)bad();
      get(contexts,ctx);
      const o=options(opt);
      const state={ctx,kind,inputs,outputs,incoming:[],outgoing:[],
        count:integer(required(o.channelCount,defCount)),
        mode:enumValue(required(o.channelCountMode,defMode),modes),
        interpretation:enumValue(required(o.channelInterpretation,defInterpretation),interpretations)};
      checkNode(state);
      nodes.set(this,state);
    }
    get context(){return get(nodes,this).ctx;}
    get numberOfInputs(){return get(nodes,this).inputs;}
    get numberOfOutputs(){return get(nodes,this).outputs;}
    get channelCount(){return get(nodes,this).count;}
    set channelCount(value){
      const n=get(nodes,this), count=integer(value);
      if(n.kind==="destination")fail("InvalidStateError");
      checkNode({...n,count});n.count=count;
    }
    get channelCountMode(){return get(nodes,this).mode;}
    set channelCountMode(value){
      const n=get(nodes,this), mode=String(value);
      if(!modes.includes(mode))return;
      checkNode({...n,mode});n.mode=mode;
    }
    get channelInterpretation(){return get(nodes,this).interpretation;}
    set channelInterpretation(value){
      const n=get(nodes,this), interpretation=String(value);
      if(!interpretations.includes(interpretation))return;
      checkNode({...n,interpretation});n.interpretation=interpretation;
    }
    connect(destination,output=0,input=0){
      const source=get(nodes,this),target=linkTo(destination);
      const out=port(source,output,true),to=nodes.has(destination)?port(target,input,false):0;
      if(source.ctx!==target.ctx)fail("InvalidAccessError");
      if(!source.outgoing.some(e=>e.target===target && e.output===out && e.input===to)){
        const edge={source,target,output:out,input:to};
        source.outgoing.push(edge);target.incoming.push(edge);
      }
      return nodes.has(destination)?destination:undefined;
    }
    disconnect(destination=undefined,output,input){
      const source=get(nodes,this);
      let target, from,to;
      if(arguments.length===1 && (destination===null || typeof destination!=="object")){
        from=port(source,destination,true);
      }else if(arguments.length){
        target=linkTo(destination);
        if(arguments.length>1) from=port(source,output,true);
        if(arguments.length>2 && nodes.has(destination))to=port(target,input,false);
      }
      let found=false;
      source.outgoing=source.outgoing.filter(edge=>{
        if(target!==undefined && edge.target!==target || from!==undefined && edge.output!==from ||
           to!==undefined && edge.input!==to)return true;
        found=true;
        const incoming=edge.target.incoming;
        incoming.splice(incoming.indexOf(edge),1);
        return false;
      });
      if(target&&!found)fail("InvalidAccessError");
    }
  }
  class AudioDestinationNode extends AudioNode {
    constructor(token=undefined,ctx,count){
      if(token!==internal)bad();
      super(token,ctx,"destination",1,0,{},count,"explicit");
    }
    get maxChannelCount(){return get(nodes,this).count;}
  }
  class GainNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"gain",1,1,init);
      nodes.get(this).gain=parameter(ctx,1,options(init).gain);
    }
    get gain(){return get(nodes,this).gain||bad();}
  }
  class DelayNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"delay",1,1,init);
      const o=options(init),n=nodes.get(this);
      n.max=number(required(o.maxDelayTime,1));
      if(n.max<=0||n.max>=180)fail("NotSupportedError");
      n.delayTime=parameter(ctx,0,o.delayTime,0,n.max);
    }
    get delayTime(){return get(nodes,this).delayTime||bad();}
  }
  class StereoPannerNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"pan",1,1,init,2,"clamped-max");
      nodes.get(this).pan=parameter(ctx,0,options(init).pan,-1,1);
    }
    get pan(){return get(nodes,this).pan||bad();}
  }
  function ports(v) {
    const count=integer(required(v,6));
    if(count<1||count>32)fail("IndexSizeError");
    return count;
  }
  class ChannelMergerNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"merge",ports(options(init).numberOfInputs),1,init,1,"explicit");
    }
  }
  class ChannelSplitterNode extends AudioNode {
    constructor(ctx,init={}){
      const count=ports(options(init).numberOfOutputs);
      super(internal,ctx,"split",1,count,init,count,"explicit","discrete");
    }
  }
  class WaveShaperNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"shape",1,1,init);
      const o=options(init),n=nodes.get(this);
      n.curve=null;
      n.oversample=enumValue(required(o.oversample,"none"),["none","2x","4x"]);
      if(o.curve!==undefined)this.curve=new Float(o.curve);
    }
    get curve(){return get(nodes,this).curve;}
    set curve(v){
      const n=get(nodes,this);
      if(v==null){n.curve=null;return;}
      const values=array(v);
      if(values.length<2)fail("InvalidAccessError");
      n.curve=values.slice();
    }
    get oversample(){return get(nodes,this).oversample;}
    set oversample(value){
      const v=String(value);
      if(["none","2x","4x"].includes(v))get(nodes,this).oversample=v;
    }
  }
  function begin(owner,time,offset,duration){
    const n=get(nodes,owner);
    if(n.begun)fail("InvalidStateError");
    n.start=max(positive(time),n.ctx.currentTime);
    n.offset=positive(offset);
    n.duration=duration===undefined?null:positive(duration);
    if(n.buffer)n.samples=acquire(n.buffer);
    n.begun=true;
    const c=get(contexts,n.ctx);
    c.scheduled.add(owner);
    if(c.realtime)armEnd(owner,n,c);
  }
  class AudioScheduledSourceNode extends AudioNode {
    constructor(token=undefined,ctx,kind,init){
      super(token,ctx,kind,0,1,init);
      const n=nodes.get(this);n.begun=false;n.stop=Infinity;
    }
    start(when=0){begin(this,when,0,undefined);}
    stop(when=0){
      const n=get(nodes,this);
      if(!n.begun)fail("InvalidStateError");
      n.stop=max(positive(when),n.ctx.currentTime);
      const c=get(contexts,n.ctx);
      if(c.realtime&&c.scheduled.has(this))armEnd(this,n,c);
    }
  }
  handler(AudioScheduledSourceNode.prototype,"ended");
  class ConstantSourceNode extends AudioScheduledSourceNode {
    constructor(ctx,init={}){
      super(internal,ctx,"constant",init);
      nodes.get(this).constant=parameter(ctx,1,options(init).offset);
    }
    get offset(){return get(nodes,this).constant||bad();}
  }
  class AudioBufferSourceNode extends AudioScheduledSourceNode {
    constructor(ctx,init={}){
      super(internal,ctx,"buffer",init);
      const n=nodes.get(this),o=options(init);
      n.buffer=null;n.assigned=false;
      n.playbackRate=parameter(ctx,1,o.playbackRate,-MAX,MAX,true);
      n.detune=parameter(ctx,0,o.detune,-MAX,MAX,true);
      this.loop=o.loop; this.loopStart=required(o.loopStart,0);this.loopEnd=required(o.loopEnd,0);
      if(o.buffer!=null)this.buffer=o.buffer;
    }
    get playbackRate(){return get(nodes,this).playbackRate||bad();}
    get detune(){return get(nodes,this).detune||bad();}
    get buffer(){return get(nodes,this).buffer;}
    set buffer(v){
      const n=get(nodes,this);
      if(v==null){n.buffer=null;n.samples=null;return;}
      get(buffers,v);
      if(n.assigned)fail("InvalidStateError");
      n.buffer=v;n.assigned=true;
      if(n.begun)n.samples=acquire(v);
    }
    get loop(){return get(nodes,this).loop;}
    set loop(v){get(nodes,this).loop=!!v;}
    get loopStart(){return get(nodes,this).loopStart;}
    set loopStart(v){get(nodes,this).loopStart=number(v);}
    get loopEnd(){return get(nodes,this).loopEnd;}
    set loopEnd(v){get(nodes,this).loopEnd=number(v);}
    start(when=0,offset=0,duration=undefined){begin(this,when,offset,duration);}
  }
  class OscillatorNode extends AudioScheduledSourceNode {
    constructor(ctx,init={}){
      super(internal,ctx,"osc",init);
      const n=nodes.get(this),o=options(init);
      if(o.periodicWave!=null)fail("NotSupportedError");
      n.frequency=parameter(ctx,440,o.frequency,-ctx.sampleRate/2,ctx.sampleRate/2);
      n.detune=parameter(ctx,0,o.detune,-153600,153600);
      n.type=enumValue(required(o.type,"sine"),["sine","square","sawtooth","triangle","custom"]);
      if(n.type==="custom")fail("InvalidStateError");
    }
    get frequency(){return get(nodes,this).frequency||bad();}
    get detune(){return get(nodes,this).detune||bad();}
    get type(){return get(nodes,this).type;}
    set type(value){
      const v=String(value);
      if(v==="custom")fail("InvalidStateError");
      if(["sine","square","sawtooth","triangle"].includes(v))get(nodes,this).type=v;
    }
  }


  // The renderer holds each connected output only for this pass.
  // A feedback loop without a supported delay is silent. Enforce limits
  // before allocating channels and before fan-in or graph descent.
  function render(ctx,end){
    const c=get(contexts,ctx),cache=new Map(),stack=new Set(),rate=c.rate;
    let words=0, work=0;
    const zero=new Float(0);
    function kernel(op,inputs=[],extra={}){
      words+=end;
      work+=end*max(1,inputs.length);
      if(words>33554432 || work>67108864 || inputs.length>34)fail("QuotaExceededError");
      const out=new Float(end);
      process(json({op,rate,...extra}),out.buffer,...inputs.map(a=>a.buffer));
      return out;
    }
    function sum(values,scale=1){
      if(!values.length)return zero;
      if(values.length===1 && scale===1)return values[0];
      while(values.length>32){
        const partial=[];
        for(let i=0;i<values.length;i+=32)partial.push(sum(values.slice(i,i+32)));
        values=partial;
      }
      return kernel("mix",values,{scale});
    }
    function convert(bus,channel,count,discrete){
      if(discrete||bus.length===count)return bus[channel]||zero;
      if(bus.length===1 && count===2)return bus[0];
      if(bus.length===2 && count===1)return sum(bus,0.5);
      return bus[channel]||zero;
    }
    function input(n,index,force){
      const sources=[];
      let count=1;
      for(const edge of n.incoming){
        if(edge.input!==index)continue;
        const planes=output(edge.source)[edge.output]||[zero];
        sources.push(planes);count=max(count,planes.length);
      }
      if(force!==undefined)count=force;
      else if(n.mode==="explicit")count=n.count;
      else if(n.mode==="clamped-max")count=min(count,n.count);
      return Array.from({length:count},(_,i)=>sum(sources.map(planes=>
        convert(planes,i,count,n.interpretation==="discrete"))));
    }
    function automation(param){
      const p=get(params,param);
      const incoming=p.incoming.length ? input(p,0,1) : [];
      return kernel("param",incoming,paramSpec(p));
    }
    function output(node){
      if(cache.has(node))return cache.get(node);
      if(stack.has(node))return [[zero]];
      if(stack.size>=256||cache.size>=8192)fail("QuotaExceededError");
      stack.add(node);
      const result=run(node);
      stack.delete(node);
      cache.set(node,result);
      return result;
    }
    function run(n){
      if(n.inputs===0){
        if(!n.begun)return [[zero]];
        const timing={start:n.start,stop:n.stop};
        switch(n.kind){
          case "constant":return [[kernel("constant",[automation(n.constant)],timing)]];
          case "osc":return [[kernel("osc",[automation(n.frequency),automation(n.detune)],{...timing,kind:n.type})]];
          case "buffer":{
            if(!n.samples?.length)return [[zero]];
            const speed=automation(n.playbackRate), detune=automation(n.detune);
            const cfg={...timing,sourceRate:n.buffer.sampleRate,offset:n.offset,duration:n.duration,
                       loop:n.loop,loopStart:n.loopStart,loopEnd:n.loopEnd};
            return [n.samples.map(a=>kernel("buffer",[a,speed,detune],cfg))];
          }
        }
      }
      if(n.kind==="merge")return [Array.from({length:n.inputs},(_,i)=>input(n,i,1)[0])];
      const planes=input(n,0);
      switch(n.kind){
        case "destination":return [planes];
        case "gain":{
          const value=automation(n.gain);
          return [planes.map(a=>kernel("gain",[a,value]))];
        }
        case "delay":{
          const value=automation(n.delayTime);
          return [planes.map(a=>kernel("delay",[a,value],{max:n.max}))];
        }
        case "pan":{
          const values=[automation(n.pan),...planes];
          return [[kernel("pan",values),kernel("pan",values,{right:true})]];
        }
        case "shape":return [n.curve ? planes.map(a=>kernel("shape",[a,n.curve],{oversample:n.oversample})) : planes];
        case "split":return planes.map(a=>[a]);
        default:fail("NotSupportedError");
      }
    }
    const planes=output(get(nodes,c.destination))[0];
    const data=get(buffers,c.rendered).data;
    for(let i=0;i<data.length;i++)if(planes[i]?.length)data[i].set(planes[i].subarray(c.frame,end),c.frame);
    c.frame=end;
  }

  class OfflineAudioCompletionEvent extends Event {
    constructor(type,init) {
      super(type,init);
      const buffer=options(init).renderedBuffer;
      get(buffers,buffer);
      completed.set(this,buffer);
    }
    get renderedBuffer(){return get(completed,this);}
  }
  const listeners=new WeakMap();
  const axes={positionX:0,positionY:0,positionZ:0,forwardX:0,forwardY:0,forwardZ:-1,upX:0,upY:1,upZ:0};
  class AudioListener {
    constructor(token=undefined,ctx){
      if(token!==internal)bad();
      const data={};
      for(const [axis,initial] of Object.entries(axes))data[axis]=parameter(ctx,initial);
      listeners.set(this,data);
    }
    setPosition(x,y,z){
      const p=get(listeners,this),v=[x,y,z].map(float);
      [p.positionX.value,p.positionY.value,p.positionZ.value]=v;
    }
    setOrientation(x,y,z,xUp,yUp,zUp){
      const p=get(listeners,this),v=[x,y,z,xUp,yUp,zUp].map(float);
      [p.forwardX.value,p.forwardY.value,p.forwardZ.value,p.upX.value,p.upY.value,p.upZ.value]=v;
    }
  }
  for(const key of Object.keys(axes)){
    Object.defineProperty(AudioListener.prototype,key,{
      get(){return get(listeners,this)[key];},enumerable:true,configurable:true
    });
  }

  function frameAt(c,now){
    return c.epoch==null?c.frame:c.frame+128*Math.floor(max(0,now-c.epoch)*c.rate/128000);
  }
  class BaseAudioContext extends EventTarget {
    constructor(token=undefined,count,length,rate){
      super();
      if(token!==internal)bad();
      const state={count,length,rate,frame:0,state:"suspended",started:false,
        scheduled:new Set(),pauses:[],destination:null,rendered:null};
      contexts.set(this,state);
      state.destination=new AudioDestinationNode(internal,this,count);
    }
    get destination(){return get(contexts,this).destination;}
    get sampleRate(){return get(contexts,this).rate;}
    get currentTime(){
      const c=get(contexts,this);
      return (c.epoch==null?c.frame:frameAt(c,performance.now()))/c.rate;
    }
    get listener(){return get(contexts,this).listener??=new AudioListener(internal,this);}
    get state(){return get(contexts,this).state;}
    get renderQuantumSize(){get(contexts,this);return 128;}
    createBuffer(numberOfChannels,length,sampleRate){
      get(contexts,this);
      if(arguments.length<3)bad();
      return new AudioBuffer({numberOfChannels,length,sampleRate});
    }
    createBufferSource(){return new AudioBufferSourceNode(this);}
    createConstantSource(){return new ConstantSourceNode(this);}
    createGain(){return new GainNode(this);}
    createDelay(maxDelayTime=1){return new DelayNode(this,{maxDelayTime});}
    createStereoPanner(){return new StereoPannerNode(this);}
    createChannelMerger(numberOfInputs=6){return new ChannelMergerNode(this,{numberOfInputs});}
    createChannelSplitter(numberOfOutputs=6){return new ChannelSplitterNode(this,{numberOfOutputs});}
    createOscillator(){return new OscillatorNode(this);}
    createWaveShaper(){return new WaveShaperNode(this);}
  }
  handler(BaseAudioContext.prototype,"statechange");
  function changeState(ctx,c,state){
    c.state=state;
    ctx.dispatchEvent(new Event("statechange"));
  }
  function advance(ctx,c){
    const next=c.pauses.shift();
    try{
      if(!c.rendered)c.rendered=new AudioBuffer({numberOfChannels:c.count,length:c.length,sampleRate:c.rate});
      const end=next?next.frame:c.length;
      if(end>c.frame)render(ctx,end);
      if(next){
        changeState(ctx,c,"suspended");
        next.resolve();
        return;
      }
      // The returned planes stop at the requested frame, but the
      // clock advances to the end of the final render quantum.
      c.frame=Math.ceil(c.frame/128)*128;
      c.state="closed";
      for(const source of c.scheduled){
        const n=get(nodes,source);
        const finish=n.kind==="buffer" && !n.loop && n.buffer
          ? n.start+min(n.duration??Infinity,max(0,n.buffer.duration-n.offset))
          : Infinity;
        n.samples=null;
        if(min(n.stop,finish)<=c.frame/c.rate)source.dispatchEvent(new Event("ended"));
      }
      c.scheduled.clear();
      const result=c.rendered;
      c.rendered=null;
      const resolve=c.resolve;
      c.reject=c.resolve=null;
      resolve(result);
      ctx.dispatchEvent(new OfflineAudioCompletionEvent("complete",{renderedBuffer:result}));
      ctx.dispatchEvent(new Event("statechange"));
    }catch(error){
      c.state="closed";
      c.scheduled.clear(); c.rendered=null;
      if(next)next.reject(error);
      for(const p of c.pauses)p.reject(error);
      c.pauses.length=0;
      const reject=c.reject;
      c.reject=c.resolve=null;
      if(reject)reject(error);
    }
  }
  // A headless sink consumes render quanta on the document clock. There
  // is no sound device or output queue. Suspended time never advances it.
  const stats=new WeakMap(),sinks=new WeakSet();
  class AudioPlaybackStats {
    constructor(token=undefined,ctx){if(token!==internal)bad();stats.set(this,ctx);}
    get totalDuration(){return get(stats,this).currentTime;}
    get underrunDuration(){get(stats,this);return 0;}
    get underrunEvents(){get(stats,this);return 0;}
    get averageLatency(){return get(stats,this).baseLatency;}
    get minimumLatency(){return get(stats,this).baseLatency;}
    get maximumLatency(){return get(stats,this).baseLatency;}
    resetLatency(){get(stats,this);}
    toJSON(){
      get(stats,this);
      return {underrunDuration:this.underrunDuration,underrunEvents:this.underrunEvents,
        totalDuration:this.totalDuration,averageLatency:this.averageLatency,
        minimumLatency:this.minimumLatency,maximumLatency:this.maximumLatency};
    }
  }
  class AudioSinkInfo {
    constructor(token=undefined){if(token!==internal)bad();sinks.add(this);}
    get type(){if(!sinks.has(this))bad();return "none";}
  }
  function sink(value){
    if(value===undefined||value==="")return "";
    if(value&&typeof value==="object"&&value.type==="none")return new AudioSinkInfo(internal);
    if(typeof value==="string")fail("NotFoundError");
    bad();
  }
  function realtime(ctx){
    const c=get(contexts,ctx);
    return c.realtime?c:bad();
  }
  function armEnd(owner,n,c){
    if(n.timer!==undefined)clearTimeout(n.timer);
    n.timer=undefined;
    if(c.epoch==null)return;
    let end=n.stop;
    if(n.kind==="buffer"){
      const duration=n.loop?Infinity:max(0,(n.buffer?.duration??0)-n.offset);
      end=min(end,n.start+min(duration,n.duration??Infinity));
    }
    if(!Number.isFinite(end))return;
    const delay=Math.ceil((end-n.ctx.currentTime)*1000);
    n.timer=setTimeout(()=>{
      if(!c.scheduled.has(owner)||c.epoch==null)return;
      if(n.ctx.currentTime<end){armEnd(owner,n,c);return;}
      c.scheduled.delete(owner);
      owner.dispatchEvent(new Event("ended"));
    },clamp(delay,1,2147483647));
  }
  function move(ctx,state){
    const c=realtime(ctx);
    if(c.state==="closed")fail("InvalidStateError");
    if(c.state===state)return;
    const now=performance.now();
    c.frame=frameAt(c,now);
    c.epoch=state==="running"?now:null;
    c.state=state;
    for(const source of c.scheduled)armEnd(source,get(nodes,source),c);
    if(state==="closed")c.scheduled.clear();
    queueMicrotask(()=>ctx.dispatchEvent(new Event("statechange")));
  }
  class AudioContext extends BaseAudioContext {
    constructor(init={}){
      const o=options(init),rate=float(required(o.sampleRate,48000));
      checkSize(2,1,rate);
      if(o.renderSizeHint!==undefined&&o.renderSizeHint!=="default"&&o.renderSizeHint!==128)
        fail("NotSupportedError");
      if(o.latencyHint!==undefined&&!["interactive","balanced","playback"].includes(o.latencyHint))
        number(o.latencyHint);
      super(internal,2,Infinity,rate);
      const c=get(contexts,this);
      c.realtime=true;
      c.sink=sink(o.sinkId);
      move(this,"running");
    }
    get baseLatency(){return 128/realtime(this).rate;}
    get outputLatency(){realtime(this);return 0;}
    get sinkId(){return realtime(this).sink;}
    get playbackStats(){return realtime(this).stats??=new AudioPlaybackStats(internal,this);}
    getOutputTimestamp(){
      const c=realtime(this),now=performance.now();
      return {contextTime:frameAt(c,now)/c.rate,performanceTime:now};
    }
    async resume(){move(this,"running");}
    async suspend(){move(this,"suspended");}
    async close(){move(this,"closed");}
    async setSinkId(id){
      const c=realtime(this);
      if(c.state==="closed")fail("InvalidStateError");
      if(!arguments.length)bad();
      const next=sink(id);
      if(typeof next===typeof c.sink)return;
      c.sink=next;
      this.dispatchEvent(new Event("sinkchange"));
    }
  }
  handler(AudioContext.prototype,"sinkchange");
  handler(AudioContext.prototype,"error");

  class OfflineAudioContext extends BaseAudioContext {
    constructor(numberOfChannels,length=undefined,sampleRate){
      let n,rate;
      if(arguments.length===1){
        const cfg=options(numberOfChannels);
        length=integer(required(cfg.length));n=integer(required(cfg.numberOfChannels,1));
        rate=float(required(cfg.sampleRate));
        if(cfg.renderSizeHint!==undefined && cfg.renderSizeHint!=="default" && cfg.renderSizeHint!==128)
          fail("NotSupportedError");
      }else{
        if(arguments.length<3)bad();
        n=integer(numberOfChannels);length=integer(length);rate=float(sampleRate);
      }
      checkSize(n,length,rate);
      super(internal,n,length,rate);
    }
    get length(){return get(contexts,this).length;}
    startRendering(){
      const c=get(contexts,this);
      if(c.started)return Promise.reject(new DOMException("Already rendered","InvalidStateError"));
      c.started=true;
      const result=new Promise((resolve,reject)=>{c.resolve=resolve;c.reject=reject;});
      c.state="running";
      queueMicrotask(()=>{this.dispatchEvent(new Event("statechange"));advance(this,c);});
      return result;
    }
    async suspend(time){
      const c=get(contexts,this), t=number(time),frame=Math.ceil(t*c.rate/128)*128;
      if(c.state==="closed"||t<0||frame>=c.length||frame<c.frame||c.pauses.some(p=>p.frame===frame))
        fail("InvalidStateError");
      if(c.pauses.length>=256)fail("QuotaExceededError");
      return new Promise((resolve,reject)=>{
        c.pauses.push({frame,resolve,reject});
        c.pauses.sort((a,b)=>a.frame-b.frame);
      });
    }
    async resume(){
      const c=get(contexts,this);
      if(!c.started||c.state==="closed")fail("InvalidStateError");
      if(c.state==="running")return;
      c.state="running";
      queueMicrotask(()=>{this.dispatchEvent(new Event("statechange"));advance(this,c);});
    }
  }
  handler(OfflineAudioContext.prototype,"complete");
  const api={BaseAudioContext,AudioListener,AudioContext,AudioPlaybackStats,AudioSinkInfo,OfflineAudioContext,OfflineAudioCompletionEvent,
    AudioBuffer,AudioParam,AudioNode,AudioDestinationNode,AudioScheduledSourceNode,
    ConstantSourceNode,AudioBufferSourceNode,GainNode,DelayNode,StereoPannerNode,
    ChannelMergerNode,ChannelSplitterNode,WaveShaperNode,OscillatorNode};
  for(const [name,type] of Object.entries(api)){
    Object.defineProperty(type.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for(const k of Object.getOwnPropertyNames(type.prototype)){
      if(k!=="constructor")Object.defineProperty(type.prototype,k,{enumerable:true});
    }
  }
  return api;
})
