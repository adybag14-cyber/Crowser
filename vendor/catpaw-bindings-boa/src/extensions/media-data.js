(convert,canTransfer) => {
  "use strict";
  // A live handle refers to read-only payload bytes. Cloning shares the
  // payload but produces a new handle whose close state is independent.
  const states = new WeakMap();
  const U8 = Uint8Array;
  const abSize = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype,"byteLength").get;
  const sabSize = typeof SharedArrayBuffer === "function"
    ? Object.getOwnPropertyDescriptor(SharedArrayBuffer.prototype,"byteLength").get : null;
  const transfer = ArrayBuffer.prototype.transfer;
  const isView = ArrayBuffer.isView;
  const LIMIT = 64 * 1024 * 1024;
  const error = message => { throw new TypeError(message); };
  const failed = () => { throw new DOMException("Cannot copy a detached or invalid media resource","DataCloneError"); };
  const get = (value,kind) => {
    const s = states.get(value);
    if (!s || s.kind !== kind) error("Illegal invocation");
    return s;
  };
  const dict = obj => {
    if (obj === null || Object(obj) !== obj) error("Expected an options dictionary");
    return obj;
  };
  const choice = (value,list) => {
    if (typeof value === "symbol") error("Expected a string");
    const key = String(value);
    if (!list.includes(key)) error("Invalid option");
    return key;
  };
  const integer = (value,min=0,max=4294967295) => {
    const n = Math.trunc(+value);
    if (!Number.isFinite(n) || n < min || n > max) error("Integer out of range");
    return n === 0 ? 0 : n;
  };
  const time = value => integer(value,-(2**63),2**63-1024);
  const byteLength = data => {
    try { return abSize.call(data); }
    catch (err) { if (sabSize) return sabSize.call(data); throw err; }
  };
  function bytes(data) {
    if (isView(data)) return new U8(data.buffer,data.byteOffset,data.byteLength);
    return new U8(data,0,byteLength(data));
  }
  function transfers(value) {
    if (value === undefined) return [];
    const list = [...value];
    for (const item of list) abSize.call(item);
    if (new Set(list).size !== list.length) failed();
    for (const item of list) if (!canTransfer(item)) failed();
    return list;
  }
  function acquire(data,length,list) {
    const src = bytes(data);
    const size = length ?? src.byteLength;
    if (size > src.byteLength) error("Insufficient media data");
    if (size > LIMIT) throw new RangeError("Media resource is too large");
    let storage;
    const move = src.byteOffset === 0 && src.buffer.byteLength === size &&
      list.includes(src.buffer) && !src.buffer.resizable;
    if (!move) storage = new U8(src.subarray(0,size)).buffer;
    for (const item of list) {
      if (move && item === src.buffer) storage = transfer.call(item);
      else transfer.call(item,0);
    }
    return storage;
  }
  const tag = (ctor,name) => {
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:name,configurable:true});
    for (const key of Object.getOwnPropertyNames(ctor.prototype)) {
      if (key !== "constructor") Object.defineProperty(ctor.prototype,key,{enumerable:true});
    }
    return ctor;
  };
  function chunkClass(kind) {
    class Chunk {
      constructor(init) {
        dict(init);
        const data=init.data, duration=init.duration;
        const length=duration === undefined ? null : integer(duration,0,2**64-2048);
        const timestamp=time(init.timestamp), list=transfers(init.transfer);
        const type=choice(init.type,["key","delta"]);
        const buffer=acquire(data,null,list);
        states.set(this,{kind,buffer,meta:{timestamp,duration:length,type}});
      }
      get byteLength() { return get(this,kind).buffer.byteLength; }
      get type() { return get(this,kind).meta.type; }
      get timestamp() { return get(this,kind).meta.timestamp; }
      get duration() { return get(this,kind).meta.duration; }
      copyTo(destination) {
        const src = new U8(get(this,kind).buffer), target=bytes(destination);
        if(target.byteLength<src.length) error("Destination is too small");
        target.set(src);
      }
    }
    Object.defineProperty(Chunk,"name",{value:kind,configurable:true});
    return tag(Chunk,kind);
  }
  const EncodedAudioChunk = chunkClass("EncodedAudioChunk");
  const EncodedVideoChunk = chunkClass("EncodedVideoChunk");
  const formats=["u8","s16","s32","f32","u8-planar","s16-planar","s32-planar","f32-planar"];
  const stride=fmt=>[1,2,4,4][formats.indexOf(fmt)%4];
  const planar=fmt=>fmt.endsWith("-planar");
  const live = item => {
    const s=get(item,"AudioData");
    if(!s.buffer) throw new DOMException("Audio data has been closed","InvalidStateError");
    return s;
  };
  function plan(item,options) {
    dict(options);
    const fmt=options.format;
    const requested=fmt===undefined ? null : choice(fmt,formats);
    const raw=options.frameCount;
    let count=raw===undefined?null:integer(raw);
    const start=options.frameOffset;
    const offset=start===undefined?0:integer(start);
    const plane=integer(options.planeIndex);
    const {buffer,meta}=live(item);
    const channels=meta.numberOfChannels, frames=meta.numberOfFrames;
    const dest=requested??meta.format;
    if(plane>=(planar(dest)?channels:1) || offset>=frames)
      throw new RangeError("Invalid plane or frame offset");
    count??=frames-offset;
    if(count>frames-offset) throw new RangeError("Invalid frame count");
    const length=count*(planar(dest)?1:channels)*stride(dest);
    if(length>LIMIT) throw new RangeError("Audio conversion is too large");
    return {buffer,format:meta.format,dest,channels,frames,offset,count,plane,length};
  }
  function newHandle(s) {
    const instance=Object.create(constructors[s.kind].prototype);
    states.set(instance,{kind:s.kind,meta:s.meta,buffer:s.buffer});
    return instance;
  }
  class AudioData {
    constructor(init){
      dict(init);
      const data=init.data, format=choice(init.format,formats);
      const numberOfChannels=integer(init.numberOfChannels,1),numberOfFrames=integer(init.numberOfFrames,1);
      const sampleRate=Math.fround(+init.sampleRate);
      if(!Number.isFinite(sampleRate)||sampleRate<=0) error("Invalid audio sample rate");
      const timestamp=time(init.timestamp),list=transfers(init.transfer);
      const length=numberOfChannels*numberOfFrames*stride(format);
      const buffer=acquire(data,length,list);
      states.set(this,{kind:"AudioData",buffer,meta:{format,numberOfFrames,numberOfChannels,sampleRate,timestamp}});
    }
    get format(){ const s=get(this,"AudioData"); return s.buffer?s.meta.format:null; }
    get sampleRate(){ const s=get(this,"AudioData"); return s.buffer?s.meta.sampleRate:0; }
    get timestamp(){ return get(this,"AudioData").meta.timestamp; }
    get duration(){ const s=get(this,"AudioData"); return s.buffer?Math.trunc(s.meta.numberOfFrames/s.meta.sampleRate*1000000):0; }
    get numberOfFrames(){ const s=get(this,"AudioData"); return s.buffer?s.meta.numberOfFrames:0; }
    get numberOfChannels(){ const s=get(this,"AudioData"); return s.buffer?s.meta.numberOfChannels:0; }
    allocationSize(options){ return plan(this,options).length; }
    copyTo(destination, options) {
      const p=plan(this,options);
      const output=bytes(destination);
      if(output.length<p.length) throw new RangeError("Destination is too small");
      if(p.format===p.dest) {
        const pos=(planar(p.format)?p.plane*p.frames+p.offset:p.offset*p.channels)*stride(p.format);
        output.set(new U8(p.buffer,pos,p.length));
      } else {
        const temp=new ArrayBuffer(p.length);
        convert(p.buffer,temp,formats.indexOf(p.format),formats.indexOf(p.dest),
          p.channels,p.frames,p.offset,p.count,p.plane);
        output.set(new U8(temp));
      }
    }
    clone() { return newHandle(live(this)); }
    close() { get(this,"AudioData").buffer=null; }
  }
  tag(AudioData,"AudioData");

  const optional=(v,allowed)=>v==null?null:choice(v,allowed);
  class VideoColorSpace{
    constructor(init={}){
      const raw=dict(init??{});
      const range=raw.fullRange;
      const fullRange=range==null?null:!!range;
      const matrix=optional(raw.matrix,["rgb","bt709","bt470bg","smpte170m","bt2020-ncl"]);
      const primaries=optional(raw.primaries,["bt709","bt470bg","smpte170m","bt2020","smpte432"]);
      const transfer=optional(raw.transfer,["bt709","smpte170m","iec61966-2-1","linear","pq","hlg"]);
      states.set(this,{kind:"VideoColorSpace",meta:{primaries,transfer,matrix,fullRange}});
    }
    get matrix(){return get(this,"VideoColorSpace").meta.matrix;}
    get primaries(){return get(this,"VideoColorSpace").meta.primaries;}
    get transfer(){return get(this,"VideoColorSpace").meta.transfer;}
    get fullRange(){return get(this,"VideoColorSpace").meta.fullRange;}
    toJSON(){return {...get(this,"VideoColorSpace").meta};}
  }
  tag(VideoColorSpace,"VideoColorSpace");
  const constructors={EncodedAudioChunk,EncodedVideoChunk,AudioData,VideoColorSpace};
  // The host calls this bridge only through the clone and message codecs.
  function codec(action,kind,input,data) {
    if(action==="receive"){
      if(!Object.hasOwn(constructors,kind) || kind==="VideoColorSpace") failed();
      return new constructors[kind]({...input,data});
    }
    const s=states.get(input);
    if(!s || s.kind!==kind || !s.buffer)failed();
    switch(action){
      case "validate":return true;
      case "clone":return newHandle(s);
      case "pack":return [s.meta,s.buffer];
      case "close":if(kind!=="AudioData")failed();s.buffer=null;return;
      default:failed();
    }
  }
  const tools={bytes,acquire,transfers,integer,choice,time,error,failed,tag,VideoColorSpace};
  return {...constructors,codec,tools};
};
