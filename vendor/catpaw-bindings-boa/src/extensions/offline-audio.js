// Offline, planar Web Audio. Buffers own samples. Node and parameter
// connections stay in this realm. The native renderer only sees a
// validated channel operation and disjoint buffers.
((process,streamBridge) => {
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
  const backing = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Float.prototype),"buffer").get;
  const bufferSize = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,"byteLength").get;
  function checkView(v,kind){
    if(originalTag.call(v)!==kind) bad();
    const buffer = backing.call(v);
    // Audio views are not [AllowShared]. The intrinsic getter checks
    // the buffer brand even when the view came from a different realm.
    bufferSize.call(buffer);
    if(buffer.detached) bad();
  }
  const array = v => {
    checkView(v,"Float32Array");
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
      initial:p.initial,events:p.events,quantum:get(contexts,p.ctx).quantum,control:p.rate==="k-rate"};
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
    const index=p.events.findIndex(e=>e.t>=t);
    const after=index<0 ? null : p.events[index];
    const ramp=after && (after.k==="lin"||after.k==="exp");
    // Only a ramp ending at or after the hold time can affect the
    // interpolation before it. Exclude steps and curves starting at t.
    const v=hold?paramAt(index<0?p:{...p,events:p.events.slice(0,index+(ramp?1:0))},t):0;
    if(index>=0)p.events.length=index;
    const prior=p.events.at(-1);
    if(prior && prior.k==="curve" && prior.t+prior.d>t){
      if(hold){
        // Retain the original interpolation rate until the held value.
        prior.stop=t;
      }else p.events.pop();
    }
    if(hold) {
      const k=ramp ? after.k : "set";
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
    if(["pan","spatial","compress","convolve"].includes(node.kind) && (node.count>2||node.mode==="max"))fail("NotSupportedError");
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
      if(n.kind==="script"&&count!==n.count)fail("NotSupportedError");
      if(n.kind==="destination"){
        if(count===n.count)return;
        if(!get(contexts,n.ctx).realtime)fail("InvalidStateError");
        if(count>this.maxChannelCount)fail("IndexSizeError");
      }
      checkNode({...n,count});n.count=count;
    }
    get channelCountMode(){return get(nodes,this).mode;}
    set channelCountMode(value){
      const n=get(nodes,this), mode=String(value);
      if(!modes.includes(mode))return;
      if(n.kind==="script"&&mode!=="explicit")fail("NotSupportedError");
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
    get maxChannelCount(){const n=get(nodes,this);return get(contexts,n.ctx).realtime?2:n.count;}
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
  const sourceAxes={positionX:0,positionY:0,positionZ:0,orientationX:1,orientationY:0,orientationZ:0};
  const distanceDefaults={refDistance:1,maxDistance:10000,rolloffFactor:1,
    coneInnerAngle:360,coneOuterAngle:360,coneOuterGain:0};
  const models=["linear","inverse","exponential"],panning=["equalpower","HRTF"];
  function stateOf(owner,kind){
    const n=get(nodes,owner);
    return n.kind===kind?n:bad();
  }
  function exposeParams(type,kind,keys){
    for(const key of keys)Object.defineProperty(type.prototype,key,{
      get(){return stateOf(this,kind)[key];},enumerable:true,configurable:true
    });
  }
  class PannerNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"spatial",1,1,init,2,"clamped-max");
      const n=nodes.get(this),o=options(init);
      n.panningModel=enumValue(required(o.panningModel,"equalpower"),panning);
      n.distanceModel=enumValue(required(o.distanceModel,"inverse"),models);
      for(const [key,def] of Object.entries(sourceAxes))n[key]=parameter(ctx,def,o[key]);
      for(const [key,def] of Object.entries(distanceDefaults))this[key]=required(o[key],def);
    }
    get panningModel(){return stateOf(this,"spatial").panningModel;}
    set panningModel(v){
      const n=stateOf(this,"spatial");
      v=String(v);
      if(panning.includes(v))n.panningModel=v;
    }
    get distanceModel(){return stateOf(this,"spatial").distanceModel;}
    set distanceModel(v){
      const n=stateOf(this,"spatial");
      v=String(v);
      if(models.includes(v))n.distanceModel=v;
    }
    setPosition(x,y,z){
      const n=stateOf(this,"spatial");
      [n.positionX.value,n.positionY.value,n.positionZ.value]=[x,y,z].map(float);
    }
    setOrientation(x,y,z){
      const n=stateOf(this,"spatial");
      [n.orientationX.value,n.orientationY.value,n.orientationZ.value]=[x,y,z].map(float);
    }
  }
  exposeParams(PannerNode,"spatial",Object.keys(sourceAxes));
  for(const key of Object.keys(distanceDefaults)){
    Object.defineProperty(PannerNode.prototype,key,{
      configurable:true,enumerable:true,
      get(){return stateOf(this,"spatial")[key];},
      set(value){
        const n=stateOf(this,"spatial"),v=number(value);
        if((key==="maxDistance"&&v<=0)||((key==="refDistance"||key==="rolloffFactor")&&v<0))
          throw new RangeError();
        if(key==="coneOuterGain"&&(v<0||v>1))fail("InvalidStateError");
        n[key]=v;
      }
    });
  }
  const biquadTypes=["lowpass","highpass","bandpass","lowshelf","highshelf","peaking","notch","allpass"];
  const filterParams=["frequency","detune","Q","gain"];
  function frequencyResponse(n,f,m,p){
    array(f);array(m);array(p);
    if(f.length!==m.length||f.length!==p.length)fail("InvalidAccessError");
    // Work on snapshots: each view may have a byte offset or overlap another.
    const frequencies=new Float(f),out=new Float(f.length);
    const op=n.kind==="iir"?{op:"response",a:n.a,b:n.b}:
      {op:"biquadResponse",kind:n.type,values:filterParams.map(k=>n[k].value)};
    for(const phase of [false,true]){
      process(json({...op,phase,rate:n.ctx.sampleRate}),out.buffer,frequencies.buffer);
      (phase?p:m).set(out);
    }
  }
  class BiquadFilterNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"biquad",1,1,init);
      const n=nodes.get(this),o=options(init);
      n.type=enumValue(required(o.type,"lowpass"),biquadTypes);
      n.frequency=parameter(ctx,350,o.frequency,0,ctx.sampleRate/2);
      n.detune=parameter(ctx,0,o.detune,-153600,153600);
      n.Q=parameter(ctx,1,o.Q);
      n.gain=parameter(ctx,0,o.gain,-MAX,40*f32(Math.log10(MAX)));
    }
    get type(){return stateOf(this,"biquad").type;}
    set type(value){
      const n=stateOf(this,"biquad"),v=String(value);
      if(biquadTypes.includes(v))n.type=v;
    }
    getFrequencyResponse(f,m,p){frequencyResponse(stateOf(this,"biquad"),f,m,p);}
  }
  exposeParams(BiquadFilterNode,"biquad",filterParams);
  function sequence(values,convert,limit){
    if(values==null||typeof values[Symbol.iterator]!=="function")bad();
    const out=[];
    for(const v of values){
      if(out.length>=limit)fail("NotSupportedError");
      out.push(convert(v));
    }
    return out;
  }
  class IIRFilterNode extends AudioNode {
    constructor(ctx,init){
      super(internal,ctx,"iir",1,1,init);
      const n=nodes.get(this),o=options(init);
      n.a=sequence(o.feedback,number,20);
      n.b=sequence(o.feedforward,number,20);
      if(!n.a.length||!n.b.length)fail("NotSupportedError");
      if(!n.a[0]||!n.b.some(v=>v!==0))fail("InvalidStateError");
    }
    getFrequencyResponse(f,m,p){frequencyResponse(stateOf(this,"iir"),f,m,p);}
  }

  function analyse(node,dest,bytes,frequency){
    const n=stateOf(node,"analyse");
    checkView(dest,bytes?"Uint8Array":"Float32Array");
    const length=n.fftSize,time=new Float(length);
    if(n.history){
      const tail=n.history.subarray(-length);
      time.set(tail,length-tail.length);
    }
    if(frequency&&!n.cached){
      const previous=n.spectrum??new Float(length/2);
      n.spectrum=new Float(length/2);
      process(json({op:"spectrum",rate:n.ctx.sampleRate,smooth:n.smoothing}),
        n.spectrum.buffer,time.buffer,previous.buffer);
      n.cached=true;
    }
    const limit=min(dest.length,frequency?length/2:length);
    for(let i=0;i<limit;i++){
      let v=frequency?20*Math.log10(n.spectrum[i]):time[i];
      if(bytes)v=clamp(Math.floor(frequency?255*(v-n.lo)/(n.hi-n.lo):128*(1+v)),0,255);
      dest[i]=v;
    }
  }
  class AnalyserNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"analyse",1,1,init);
      const n=nodes.get(this),o=options(init);
      n.lo=number(required(o.minDecibels,-100));
      n.hi=number(required(o.maxDecibels,-30));
      if(n.lo>=n.hi)fail("IndexSizeError");
      this.fftSize=required(o.fftSize,2048);
      this.smoothingTimeConstant=required(o.smoothingTimeConstant,0.8);
    }
    get frequencyBinCount(){return stateOf(this,"analyse").fftSize/2;}
    get fftSize(){return stateOf(this,"analyse").fftSize;}
    set fftSize(value){
      const n=stateOf(this,"analyse"),v=integer(value);
      if(v<32||v>32768||(v&(v-1)))fail("IndexSizeError");
      if(n.fftSize!==v){n.spectrum=null;n.cached=false;n.fftSize=v;}
    }
    get minDecibels(){return stateOf(this,"analyse").lo;}
    set minDecibels(value){
      const n=stateOf(this,"analyse"),v=number(value);
      if(v>=n.hi)fail("IndexSizeError");
      n.lo=v;
    }
    get maxDecibels(){return stateOf(this,"analyse").hi;}
    set maxDecibels(value){
      const n=stateOf(this,"analyse"),v=number(value);
      if(v<=n.lo)fail("IndexSizeError");
      n.hi=v;
    }
    get smoothingTimeConstant(){return stateOf(this,"analyse").smoothing;}
    set smoothingTimeConstant(value){
      const n=stateOf(this,"analyse"),v=number(value);
      if(v<0||v>1)fail("IndexSizeError");
      n.smoothing=v;
    }
    getFloatFrequencyData(data){analyse(this,data,false,true);}
    getByteFrequencyData(data){analyse(this,data,true,true);}
    getFloatTimeDomainData(data){analyse(this,data,false,false);}
    getByteTimeDomainData(data){analyse(this,data,true,false);}
  }
  class ConvolverNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"convolve",1,1,init,2,"clamped-max");
      const n=nodes.get(this),o=options(init);
      n.normalize=!o.disableNormalization;
      this.buffer=o.buffer??null;
    }
    get normalize(){return stateOf(this,"convolve").normalize;}
    set normalize(v){stateOf(this,"convolve").normalize=!!v;}
    get buffer(){return stateOf(this,"convolve").buffer;}
    set buffer(value){
      const n=stateOf(this,"convolve");
      if(value==null){n.buffer=null;n.response=null;return;}
      const b=get(buffers,value);
      if(![1,2,4].includes(b.data.length)||n.ctx.sampleRate!==b.rate)fail("NotSupportedError");
      const planes=acquire(value);
      n.scale=1;
      if(planes.length&&n.normalize){
        const power=new Float(1);
        process(json({op:"power",rate:b.rate}),power.buffer,...planes.map(a=>a.buffer));
        const rms=Number.isFinite(power[0])?max(power[0],0.000125):0.000125;
        n.scale=0.00125*44100/(b.rate*rms)*(planes.length===4?0.5:1);
      }
      n.buffer=value;n.response=planes;
    }
  }
  const dynamics={threshold:[-24,-100,0],knee:[30,0,40],ratio:[12,1,20],
    attack:[0.003,0,1],release:[0.25,0,1]};
  class DynamicsCompressorNode extends AudioNode {
    constructor(ctx,init={}){
      super(internal,ctx,"compress",1,1,init,2,"clamped-max");
      const n=nodes.get(this),o=options(init);
      for(const [key,[def,lo,hi]] of Object.entries(dynamics))
        n[key]=parameter(ctx,def,o[key],lo,hi,true);
      n.reduction=0;
    }
    get reduction(){return stateOf(this,"compress").reduction;}
  }
  exposeParams(DynamicsCompressorNode,"compress",Object.keys(dynamics));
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
  const waves=new WeakMap();
  class PeriodicWave {
    constructor(ctx,init={}){
      get(contexts,ctx);
      const o=options(init);
      let real=o.real===undefined?null:sequence(o.real,float,32768);
      let imag=o.imag===undefined?null:sequence(o.imag,float,32768);
      if(!real&&!imag)imag=[0,1];
      const size=(real??imag).length;
      if(size<2||imag&&imag.length!==size)fail("IndexSizeError");
      const table=new Float(max(16384,2**Math.ceil(Math.log2(2*size))));
      process(json({op:"wave",rate:ctx.sampleRate,normalize:!o.disableNormalization}),
        table.buffer,new Float(real??size).buffer,new Float(imag??size).buffer);
      waves.set(this,table);
    }
  }

  const processingEvents=new WeakMap();
  class AudioProcessingEvent extends Event {
    constructor(type,init){
      super(type,init);
      const o=options(init),inputBuffer=o.inputBuffer,outputBuffer=o.outputBuffer;
      get(buffers,inputBuffer);get(buffers,outputBuffer);
      processingEvents.set(this,{inputBuffer,outputBuffer,playbackTime:number(o.playbackTime)});
    }
    get playbackTime(){return get(processingEvents,this).playbackTime;}
    get inputBuffer(){return get(processingEvents,this).inputBuffer;}
    get outputBuffer(){return get(processingEvents,this).outputBuffer;}
  }
  class ScriptProcessorNode extends AudioNode {
    constructor(token=undefined,ctx,size,inputs,outputs){
      if(token!==internal)bad();
      if(!inputs&&!outputs)fail("IndexSizeError");
      if(inputs>32||outputs>32)fail("IndexSizeError");
      if(size===0)size=max(4096,ctx.renderQuantumSize);
      if(size<256||size>16384||(size&(size-1)))fail("IndexSizeError");
      if(size%ctx.renderQuantumSize)fail("NotSupportedError");
      super(token,ctx,"script",1,1,{},max(1,inputs),"explicit");
      const n=nodes.get(this);
      n.owner=this;n.size=size;n.inputChannels=inputs;n.outputChannels=outputs;n.processed=0;
    }
    get bufferSize(){return stateOf(this,"script").size;}
  }
  handler(ScriptProcessorNode.prototype,"audioprocess");
  class OscillatorNode extends AudioScheduledSourceNode {
    constructor(ctx,init={}){
      super(internal,ctx,"osc",init);
      const n=nodes.get(this),o=options(init);
      n.frequency=parameter(ctx,440,o.frequency,-ctx.sampleRate/2,ctx.sampleRate/2);
      n.detune=parameter(ctx,0,o.detune,-153600,153600);
      n.type=enumValue(required(o.type,"sine"),["sine","square","sawtooth","triangle","custom"]);
      if(o.periodicWave!==undefined)this.setPeriodicWave(o.periodicWave);
      else if(n.type==="custom")fail("InvalidStateError");
    }
    setPeriodicWave(wave){
      const n=stateOf(this,"osc");
      n.table=get(waves,wave);n.type="custom";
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
      if(bus.length===1){
        if(count===2||count===4)return channel<2?bus[0]:zero;
        if(count===6)return channel===2?bus[0]:zero;
      }
      if(bus.length===2 && count===1)return sum(bus,0.5);
      if(bus.length===4){
        if(count===1)return sum(bus,0.25);
        if(count===2)return sum([bus[channel],bus[channel+2]],0.5);
        if(count===6)return channel<2?bus[channel]:channel<4?zero:bus[channel-2];
      }
      if(bus.length===6){
        const [left,right,center,,sl,sr]=bus;
        if(count===1)return sum([sum([left,right],Math.SQRT1_2),center,sum([sl,sr],0.5)]);
        if(count===2)return sum([bus[channel],sum([center,bus[channel+4]],Math.SQRT1_2)]);
        if(count===4)return channel<2?sum([bus[channel],sum([center],Math.SQRT1_2)]):bus[channel+2];
      }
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
          case "osc":{
            const inputs=[automation(n.frequency),automation(n.detune)];
            if(n.type==="custom")inputs.push(n.table);
            return [[kernel("osc",inputs,{...timing,kind:n.type})]];
          }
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
        case "script":{
          // Double buffering makes the output of one callback available
          // two blocks later. Never re-dispatch a block across suspend().
          const size=n.size;
          if(n.outputChannels*c.length>16777216||end/size>32768)fail("QuotaExceededError");
          n.data??=Array.from({length:n.outputChannels},()=>new Float(c.length));
          for(;n.processed+size<=end;n.processed+=size){
            const buffer=channels=>new AudioBuffer({sampleRate:rate,length:size,numberOfChannels:max(1,channels)});
            const inputBuffer=buffer(n.inputChannels),outputBuffer=buffer(n.outputChannels);
            for(let j=0;j<n.inputChannels;j++)
              inputBuffer.copyToChannel(planes[j].subarray(n.processed,n.processed+size),j);
            const playback=n.processed+2*size;
            n.owner.dispatchEvent(new AudioProcessingEvent("audioprocess",
              {inputBuffer,outputBuffer,playbackTime:playback/rate}));
            if(playback<c.length)for(let j=0;j<n.outputChannels;j++)
              n.data[j].set(outputBuffer.getChannelData(j).subarray(0,c.length-playback),playback);
          }
          return [n.data];
        }
        case "analyse":{
          n.history=convert(planes,0,1,false).slice(-32768);
          n.cached=false;
          return [planes];
        }
        case "convolve":{
          const ir=n.response;
          if(!ir?.length)return [[zero]];
          const apply=(a,b)=>kernel("convolve",[planes[a%planes.length],ir[b%ir.length]],{scale:n.scale});
          if(ir.length===4)return [[sum([apply(0,0),apply(1,2)]),sum([apply(0,1),apply(1,3)])]];
          return [planes.length===1&&ir.length===1?[apply(0,0)]:[apply(0,0),apply(1,1)]];
        }
        case "compress":{
          const inputs=[...Object.keys(dynamics).map(k=>automation(n[k])),...planes];
          const gain=kernel("compression",inputs);
          n.reduction=kernel("compression",inputs,{meter:true}).at(-1);
          const latency=new Float(end).fill(0.006);
          return [planes.map(a=>kernel("gain",[kernel("delay",[a,latency],{max:0.006}),gain]))];
        }
        case "iir":return [planes.map(a=>kernel("iir",[a],{a:n.a,b:n.b}))];
        case "biquad":{
          const values=filterParams.map(k=>automation(n[k]));
          return [planes.map(a=>kernel("biquad",[a,...values],{kind:n.type}))];
        }
        case "spatial":{
          const listener=get(listeners,ctx.listener);
          const values=[...Object.keys(sourceAxes).map(k=>automation(n[k])),
            ...Object.keys(axes).map(k=>automation(listener[k])),...planes];
          const settings={model:n.distanceModel,hrtf:n.panningModel==="HRTF",quantum:c.quantum};
          for(const key of Object.keys(distanceDefaults))settings[key]=n[key];
          return [[kernel("spatial",values,settings),kernel("spatial",values,{...settings,right:true})]];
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

  function renderSize(hint,rate){
    if(hint===undefined||hint==="default"||hint==="hardware")return 128;
    if(typeof hint!=="number")bad();
    const n=integer(hint);
    if(!n||n>rate*6)fail("NotSupportedError");
    return n;
  }
  function frameAt(c,now){
    return c.epoch==null?c.frame:c.frame+c.quantum*Math.floor(max(0,now-c.epoch)*c.rate/(1000*c.quantum));
  }
  class MediaStreamAudioDestinationNode extends AudioNode {
    constructor(ctx,init={}){
      const c=realtime(ctx);
      super(internal,ctx,"streamDestination",1,0,init,2,"explicit");
      const state=nodes.get(this);
      state.stream=streamBridge("destination",this,{
        sampleRate:c.rate,get channelCount(){return state.count;}
      });
    }
    get stream(){return stateOf(this,"streamDestination").stream;}
  }
  class MediaStreamAudioSourceNode extends AudioNode {
    constructor(ctx,init){
      realtime(ctx);
      const stream=options(init).mediaStream;
      const track=streamBridge("stream",stream);
      super(internal,ctx,"streamSource",0,1,{});
      Object.assign(nodes.get(this),{stream,track});
    }
    get mediaStream(){return stateOf(this,"streamSource").stream;}
  }
  class MediaStreamTrackAudioSourceNode extends AudioNode {
    constructor(ctx,init){
      realtime(ctx);
      const track=streamBridge("track",options(init).mediaStreamTrack);
      super(internal,ctx,"trackSource",0,1,{});
      nodes.get(this).track=track;
    }
  }
  const mediaSources=new WeakSet();
  class MediaElementAudioSourceNode extends AudioNode {
    constructor(ctx,init){
      realtime(ctx);
      const element=options(init).mediaElement;
      if(!(element instanceof HTMLMediaElement))bad();
      if(mediaSources.has(element))fail("InvalidStateError");
      super(internal,ctx,"media",0,1,{});
      mediaSources.add(element);
      nodes.get(this).element=element;
    }
    get mediaElement(){return stateOf(this,"media").element;}
  }

  // RIFF/WAVE PCM and IEEE float. Validate chunk bounds before allocating
  // the planar destination, and resample on the destination context clock.
  function decodeWave(bytes,rate){
    const view=new DataView(bytes);
    const u16=i=>view.getUint16(i,true),u32=i=>view.getUint32(i,true);
    const code=i=>view.getUint32(i);
    const invalid=()=>fail("EncodingError");
    if(bytes.byteLength<12||code(0)!==0x52494646||code(8)!==0x57415645)invalid();
    const end=min(8+u32(4),bytes.byteLength);
    let format,count,hz,step,bits,data,size;
    for(let at=12;at+8<=end;){
      const id=code(at),n=u32(at+4);
      at+=8;
      if(at+n>end)invalid();
      if(id===0x666d7420){
        if(n<16)invalid();
        format=u16(at);count=u16(at+2);hz=u32(at+4);step=u16(at+12);bits=u16(at+14);
        if(format===65534&&n>=40)format=u16(at+24);
      }else if(id===0x64617461&&data===undefined){
        data=at;size=n;
      }
      at+=n+(n&1);
    }
    if(!count||count>32||!hz||!size||!step||step!==bits*count/8||
       !(format===1&&[8,16,24,32].includes(bits)||format===3&&[32,64].includes(bits)))invalid();
    const frames=Math.floor(size/step),length=Math.floor(frames*rate/hz);
    if(!length||length*count>16777216)invalid();
    const result=new AudioBuffer({length,numberOfChannels:count,sampleRate:rate});
    function sample(at){
      if(format===3)return bits===32?view.getFloat32(at,true):view.getFloat64(at,true);
      if(bits===8)return (view.getUint8(at)-128)/128;
      if(bits===16)return view.getInt16(at,true)/32768;
      if(bits===24)return (u16(at)+(view.getInt8(at+2)<<16))/8388608;
      return view.getInt32(at,true)/2147483648;
    }
    for(let ch=0;ch<count;ch++){
      const dest=result.getChannelData(ch),start=data+ch*(bits/8);
      for(let i=0;i<length;i++){
        const pos=i*hz/rate,j=Math.floor(pos),at=start+j*step,a=sample(at);
        dest[i]=j+1<frames?a+(sample(at+step)-a)*(pos-j):a;
      }
    }
    return result;
  }

  class BaseAudioContext extends EventTarget {
    constructor(token=undefined,count,length,rate,quantum=128){
      super();
      if(token!==internal)bad();
      const state={count,length,rate,quantum,frame:0,state:"suspended",started:false,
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
    get renderQuantumSize(){return get(contexts,this).quantum;}
    createBuffer(numberOfChannels,length,sampleRate){
      get(contexts,this);
      if(arguments.length<3)bad();
      return new AudioBuffer({numberOfChannels,length,sampleRate});
    }
    async decodeAudioData(data,success=null,error=null){
      const c=get(contexts,this);
      if(!(data instanceof ArrayBuffer)||success!==null&&typeof success!=="function"||
         error!==null&&typeof error!=="function")bad();
      const bytes=data.detached?null:data.transfer();
      await Promise.resolve();
      let decoded;
      try{
        if(!bytes)fail("DataCloneError");
        decoded=decodeWave(bytes,c.rate);
      }catch(reason){
        if(error)queueMicrotask(()=>error(reason));
        throw reason;
      }
      if(success)queueMicrotask(()=>success(decoded));
      return decoded;
    }
    createBufferSource(){return new AudioBufferSourceNode(this);}
    createConstantSource(){return new ConstantSourceNode(this);}
    createGain(){return new GainNode(this);}
    createDelay(maxDelayTime=1){return new DelayNode(this,{maxDelayTime});}
    createBiquadFilter(){return new BiquadFilterNode(this);}
    createIIRFilter(feedforward,feedback){return new IIRFilterNode(this,{feedforward,feedback});}
    createAnalyser(){return new AnalyserNode(this);}
    createConvolver(){return new ConvolverNode(this);}
    createDynamicsCompressor(){return new DynamicsCompressorNode(this);}
    createScriptProcessor(bufferSize=0,inputChannels=2,outputChannels=2){
      get(contexts,this);
      return new ScriptProcessorNode(internal,this,integer(bufferSize),integer(inputChannels),integer(outputChannels));
    }
    createPeriodicWave(real,imag,constraints={}){
      if(arguments.length<2)bad();
      return new PeriodicWave(this,{real,imag,disableNormalization:options(constraints).disableNormalization});
    }
    createPanner(){return new PannerNode(this);}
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
      c.frame=Math.ceil(c.frame/c.quantum)*c.quantum;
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
      const quantum=renderSize(o.renderSizeHint,rate);
      if(o.latencyHint!==undefined&&!["interactive","balanced","playback"].includes(o.latencyHint))
        number(o.latencyHint);
      super(internal,2,Infinity,rate,quantum);
      const c=get(contexts,this);
      c.realtime=true;
      c.sink=sink(o.sinkId);
      move(this,"running");
    }
    createMediaStreamSource(mediaStream){return new MediaStreamAudioSourceNode(this,{mediaStream});}
    createMediaStreamTrackSource(mediaStreamTrack){return new MediaStreamTrackAudioSourceNode(this,{mediaStreamTrack});}
    createMediaStreamDestination(){return new MediaStreamAudioDestinationNode(this);}
    createMediaElementSource(mediaElement){return new MediaElementAudioSourceNode(this,{mediaElement});}
    get baseLatency(){const c=realtime(this);return c.quantum/c.rate;}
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
      let n,rate,quantum;
      if(arguments.length===1){
        const cfg=options(numberOfChannels);
        length=integer(required(cfg.length));n=integer(required(cfg.numberOfChannels,1));
        rate=float(required(cfg.sampleRate));
        quantum=renderSize(cfg.renderSizeHint,rate);
      }else{
        if(arguments.length<3)bad();
        n=integer(numberOfChannels);length=integer(length);rate=float(sampleRate);
      }
      checkSize(n,length,rate);
      super(internal,n,length,rate,quantum);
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
      const c=get(contexts,this), t=number(time),frame=Math.ceil(t*c.rate/c.quantum)*c.quantum;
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
    ConstantSourceNode,AudioBufferSourceNode,GainNode,DelayNode,StereoPannerNode,PannerNode,BiquadFilterNode,IIRFilterNode,
    MediaStreamAudioSourceNode,MediaStreamTrackAudioSourceNode,MediaStreamAudioDestinationNode,
    MediaElementAudioSourceNode,PeriodicWave,AudioProcessingEvent,ScriptProcessorNode,
    AnalyserNode,ConvolverNode,DynamicsCompressorNode,
    ChannelMergerNode,ChannelSplitterNode,WaveShaperNode,OscillatorNode};
  for(const [name,type] of Object.entries(api)){
    Object.defineProperty(type.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for(const k of Object.getOwnPropertyNames(type.prototype)){
      if(k==="constructor")continue;
      const desc=Object.getOwnPropertyDescriptor(type.prototype,k);
      if(desc.get?.name==="get")Object.defineProperty(desc.get,"name",{value:"get "+k});
      if(desc.set?.name==="set")Object.defineProperty(desc.set,"name",{value:"set "+k});
      Object.defineProperty(type.prototype,k,{enumerable:true});
    }
  }
  return api;
})
