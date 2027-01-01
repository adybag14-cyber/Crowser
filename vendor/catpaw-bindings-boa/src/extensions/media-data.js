(convert,canTransfer,expandPCM,secure,windowRealm) => {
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
  // The control queue is separate from media handles. An unsupported
  // configuration closes the codec asynchronously, even when flush() was
  // called in the same task. Reset invalidates pending work by generation.
  function codecs() {
    const privateState = new WeakMap();
    const invalid = () => new DOMException("Invalid codec state","InvalidStateError");
    const abort = () => new DOMException("Codec operation aborted","AbortError");
    const number = v => Number.isFinite(+v) ? +v : error("Expected a finite number");
    const string = v => `${v}`;
    const hardware = v => choice(v,["no-preference","prefer-hardware","prefer-software"]);
    function config(input,audio,encode) {
      dict(input);
      const c = {};
      const read = (name,convert,otherwise=undefined) => {
        const value = input[name];
        if (value !== undefined) c[name] = convert(value);
        else if (otherwise !== undefined) c[name] = otherwise;
      };
      if (encode && !audio) read("alpha",v=>choice(v,["keep","discard"]),"discard");
      if (encode) {
        read("bitrate",v=>integer(v,1,audio ? 0xffffffff : 2**64-2048));
        read("bitrateMode",v=>choice(v,audio ? ["constant","variable"] : ["constant","variable","quantizer"]),"variable");
      }
      read("codec",string);
      if (!c.codec || !/[^\t\n\f\r ]/.test(c.codec)) error("Missing codec");
      if (!encode && !audio) {
        read("codedHeight",v=>integer(v,1));
        read("codedWidth",v=>integer(v,1));
        read("colorSpace",v=>new VideoColorSpace(v).toJSON());
      }
      if (!encode) read("description",v=>acquire(v,null,[]));
      if (audio) {
        c.numberOfChannels = integer(input.numberOfChannels,1);
        c.sampleRate = integer(input.sampleRate,1);
        if (encode && c.codec === "opus") {
          const o = input.opus ?? {};
          dict(o);
          const frameDuration = integer(o.frameDuration ?? 20000,2500,120000);
          if (frameDuration % 2500 || c.bitrate < 6000) error("Invalid Opus configuration");
          c.opus = {
            format:choice(o.format ?? "opus",["opus","ogg"]),frameDuration,
            complexity:integer(o.complexity ?? 9,0,10),
            packetlossperc:integer(o.packetlossperc ?? 0,0,100),
            useinbandfec:!!o.useinbandfec,usedtx:!!o.usedtx
          };
        }
      } else {
        if (encode) {
          read("contentHint",string);
          read("displayHeight",v=>integer(v,1));
          read("displayWidth",v=>integer(v,1));
          read("framerate",number);
        } else {
          read("displayAspectHeight",v=>integer(v,1));
          read("displayAspectWidth",v=>integer(v,1));
          if (!!c.codedWidth !== !!c.codedHeight || !!c.displayAspectWidth !== !!c.displayAspectHeight)
            error("Incomplete dimensions");
          read("flip",Boolean,false);
        }
        read("hardwareAcceleration",hardware,"no-preference");
        if (encode) {
          c.height = integer(input.height,1);
          read("latencyMode",v=>choice(v,["quality","realtime"]),"quality");
          read("scalabilityMode",string);
          c.width = integer(input.width,1);
        } else {
          read("optimizeForLatency",Boolean,false);
          read("rotation",number,0);
        }
      }
      return c;
    }
    const pcm = new Map([
      ["pcm-u8","u8"],["pcm-s16","s16"],["pcm-s24","s32"],["pcm-s32","s32"],
      ["pcm-f32","f32"],["alaw","s16"],["ulaw","s16"]
    ]);
    function supported(c,audio,encode) {
      // Only advertise codecs with an actual implementation in this realm.
      return audio && !encode && pcm.has(c.codec) && c.numberOfChannels <= 32 && c.sampleRate <= 384000;
    }
    function cancel(s,closed,reason) {
      s.generation++;
      s.state = closed ? "closed" : "unconfigured";
      s.queue = 0;
      for (const reject of s.flushes) reject(reason);
      s.flushes.clear();
      s.config = null;
    }
    function fail(s,reason) {
      cancel(s,true,reason);
      const callback = s.error;
      callback(reason);
    }
    function make(kind,audio,encode) {
      const queue = encode ? "encodeQueueSize" : "decodeQueueSize";
      const submit = encode ? "encode" : "decode";
      const state = receiver => {
        const s = privateState.get(receiver);
        if (s?.kind !== kind) error("Illegal invocation");
        return s;
      };
      class Codec extends EventTarget {
        constructor(init) {
          super();
          dict(init);
          const onError = init.error, output = init.output;
          if (typeof onError !== "function" || typeof output !== "function") error("Missing codec callbacks");
          privateState.set(this,{kind,error:onError,output,queue:0,state:"unconfigured",
            generation:0,flushes:new Set(),ondequeue:null,config:null});
        }
        static async isConfigSupported(input) {
          const c = config(input,audio,encode);
          return {supported:supported(c,audio,encode),config:c};
        }
        get state() { return state(this).state; }
        get [queue]() { return state(this).queue; }
        get ondequeue() { return state(this).ondequeue; }
        set ondequeue(value) {
          const s = state(this);
          if (s.ondequeue) this.removeEventListener("dequeue",s.ondequeue);
          s.ondequeue = typeof value === "function" ? value : null;
          if (s.ondequeue) this.addEventListener("dequeue",s.ondequeue);
        }
        configure(input) {
          const s = state(this);
          const c = config(input,audio,encode);
          if (s.state === "closed") throw invalid();
          s.state = "configured";
          s.config = c;
          s.keyRequired = true;
          const generation = s.generation;
          if (!supported(c,audio,encode)) setTimeout(()=>{
            if (s.generation === generation) fail(s,new DOMException("Unsupported codec configuration","NotSupportedError"));
          },0);
        }
        [submit](item,options = undefined) {
          const s = state(this);
          if (encode) {
            if (audio) live(item);
            else if (!(item instanceof VideoFrame) || !item.codedWidth) error("Invalid video frame");
            if (!audio && options != null) dict(options);
          } else get(item,audio ? "EncodedAudioChunk" : "EncodedVideoChunk");
          if (s.state !== "configured") throw invalid();
          if (!encode && s.keyRequired && item.type !== "key") throw new DOMException("Key chunk required","DataError");
          s.keyRequired = false;
          s.queue++;
          const generation = s.generation, c = s.config;
          if (!supported(c,audio,encode)) return;
          const {meta,buffer} = get(item,"EncodedAudioChunk");
          setTimeout(()=>{
            if (generation !== s.generation) return;
            --s.queue;
            this.dispatchEvent(new Event("dequeue"));
            if (generation !== s.generation) return;
            const format = pcm.get(c.codec);
            let data;
            try {
              data = c.codec === "pcm-s24" || c.codec === "ulaw" || c.codec === "alaw"
                ? expandPCM(buffer,c.codec) : buffer;
            } catch {
              fail(s,new DOMException("Invalid PCM packet","EncodingError"));
              return;
            }
            const numberOfFrames = data.byteLength/(stride(format)*c.numberOfChannels);
            if (!numberOfFrames || !Number.isInteger(numberOfFrames)) {
              fail(s,new DOMException("Incomplete PCM data","EncodingError"));
              return;
            }
            const output = s.output;
            output(new AudioData({format,numberOfFrames,numberOfChannels:c.numberOfChannels,
              sampleRate:c.sampleRate,timestamp:meta.timestamp,data}));
          },0);
        }
        async flush() {
          const s = state(this);
          if (s.state !== "configured") throw invalid();
          s.keyRequired = true;
          return new Promise((resolve,reject)=>{
            s.flushes.add(reject);
            setTimeout(()=>{if (s.flushes.delete(reject)) resolve();},0);
          });
        }
        reset() {
          const s = state(this);
          if (s.state === "closed") throw invalid();
          cancel(s,false,abort());
        }
        close() {
          const s = state(this);
          if (s.state === "closed") throw invalid();
          cancel(s,true,abort());
        }
      }
      Object.defineProperty(Codec,"name",{value:kind,configurable:true});
      Object.defineProperty(Codec,"isConfigSupported",{enumerable:true});
      return tag(Codec,kind);
    }
    return {
      AudioDecoder:make("AudioDecoder",true,false), VideoDecoder:make("VideoDecoder",false,false),
      AudioEncoder:make("AudioEncoder",true,true), VideoEncoder:make("VideoEncoder",false,true)
    };
  }

  // Still image decoding uses the same bitmap decoder and limits as the
  // canvas pipeline. Metadata and pixel decoding have separate lifetimes.
  function images() {
    const token = {};
    const decoder = o => get(o,"ImageDecoder");
    const tracks = o => get(o,"ImageTrackList").owner;
    const track = o => get(o,"ImageTrack").owner;
    const supported = type => type === "image/png" || type === "image/jpeg";
    const aborted = () => new DOMException("Image decoding aborted","AbortError");
    const invalid = () => new DOMException("Invalid image decoder state","InvalidStateError");
    const encoding = () => new DOMException("Invalid image data","EncodingError");
    const mime = value => {
      if (typeof value === "symbol") error("Expected a MIME type");
      return String(value).replace(/[A-Z]/g,c=>c.toLowerCase());
    };
    function cancel(s) {
      for (const reject of s.pending) reject(aborted());
      s.pending.clear();
    }
    class ImageTrack {
      constructor(key=undefined,owner) {
        if (key !== token) error("Illegal constructor");
        states.set(this,{kind:"ImageTrack",owner});
      }
      get animated() { track(this); return false; }
      get frameCount() { track(this); return 1; }
      get repetitionCount() { track(this); return 0; }
      get selected() { return track(this).selected; }
      set selected(value) {
        const s = track(this);
        if (s.selected !== !!value && !s.closed) {
          cancel(s);
          s.selected = !!value;
        }
      }
    }
    class ImageTrackList {
      constructor(key=undefined,owner) {
        if (key !== token) error("Illegal constructor");
        states.set(this,{kind:"ImageTrackList",owner});
      }
      get ready() {
        try { return tracks(this).ready; } catch (e) { return Promise.reject(e); }
      }
      get length() { return tracks(this).track ? 1 : 0; }
      get selectedIndex() { return tracks(this).selected ? 0 : -1; }
      get selectedTrack() {
        const s = tracks(this);
        return s.selected ? s.track : null;
      }
    }
    async function collect(s) {
      let length = 0;
      const parts = [];
      while (!s.closed) {
        const {value,done} = await s.reader.read();
        if (done) break;
        if (!(value instanceof U8) || value.length > LIMIT-length) throw encoding();
        length += value.length;
        parts.push(new U8(value));
      }
      if (s.closed) throw aborted();
      const data = new U8(length);
      let offset = 0;
      for (const part of parts) {
        data.set(part,offset);
        offset += part.length;
      }
      s.data = data.buffer;
      s.complete = true;
    }
    async function metadata(s) {
      if (!supported(s.type)) throw new DOMException("Unsupported image type","NotSupportedError");
      await s.completed;
      if (s.closed) throw aborted();
      const bytes = new U8(s.data);
      if (s.type === "image/png") {
        if (bytes.length < 33 || ![137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82].every((v,i)=>bytes[i]===v))
          throw encoding();
        const header = new DataView(s.data);
        if (!header.getUint32(16) || !header.getUint32(20)) throw encoding();
      } else if (bytes[0] !== 255 || bytes[1] !== 216 || bytes[2] !== 255) throw encoding();
      s.track = new ImageTrack(token,s);
      s.selected = true;
      Object.defineProperty(s.tracks,0,{value:s.track,enumerable:true,configurable:true});
    }
    async function pixels(s,index,request) {
      await s.ready;
      if (!s.pending.has(request)) throw aborted();
      if (!s.selected) throw invalid();
      if (s.failure) throw s.failure;
      if (index) throw new RangeError("Frame index out of bounds");
      const blob = new Blob([s.data],{type:s.type});
      let bitmap;
      try {
        bitmap = await createImageBitmap(blob,s.options);
        if (!s.pending.has(request)) throw aborted();
        return {image:new VideoFrame(bitmap,{timestamp:0}),complete:true};
      } catch (e) {
        if (!s.pending.has(request)) throw aborted();
        s.failure = encoding();
        throw s.failure;
      } finally { bitmap?.close(); }
    }
    class ImageDecoder {
      constructor(init) {
        dict(init);
        const options = {colorSpaceConversion:choice(init.colorSpaceConversion ?? "default",["default","none"])};
        const data = init.data, h = init.desiredHeight, w = init.desiredWidth;
        if ((h === undefined) !== (w === undefined)) error("Incomplete image dimensions");
        if (h !== undefined) {
          options.resizeHeight = integer(h,1);
          options.resizeWidth = integer(w,1);
        }
        const list = transfers(init.transfer);
        if (init.type === undefined) error("Missing image type");
        const type = mime(init.type);
        const s = {kind:"ImageDecoder",type,options,pending:new Set(),closed:false,selected:false,track:null};
        if (data instanceof ReadableStream) {
          if (data.locked) error("Image stream already locked");
          s.reader = data.getReader();
          for (const item of list) transfer.call(item,0);
          s.complete = false;
          s.completed = collect(s);
        } else {
          if (!bytes(data).length) error("Empty image");
          s.data = acquire(data,null,list);
          s.complete = true;
          s.completed = Promise.resolve();
        }
        s.tracks = new ImageTrackList(token,s);
        states.set(this,s);
        s.queue = Promise.resolve();
        s.ready = metadata(s);
        s.ready.catch(()=>{});
      }
      static async isTypeSupported(type) {
        if (!arguments.length) error("Missing image type");
        return supported(mime(type));
      }
      get type() { return decoder(this).type; }
      get complete() { return decoder(this).complete; }
      get completed() {
        try { return decoder(this).completed; } catch (e) { return Promise.reject(e); }
      }
      get tracks() { return decoder(this).tracks; }
      async decode(options={}) {
        const s = decoder(this);
        const index = integer(dict(options ?? {}).frameIndex ?? 0);
        if (s.closed || (s.track && !s.selected)) throw invalid();
        return new Promise((resolve,reject)=>{
          s.pending.add(reject);
          // Decode in request order. An earlier fatal decoding error takes
          // precedence over later range checks, including buffered images.
          const run = () => pixels(s,index,reject);
          s.queue = s.queue.then(run).then(resolve,reject).finally(()=>s.pending.delete(reject));
        });
      }
      reset() { cancel(decoder(this)); }
      close() {
        const s = decoder(this);
        if (s.closed) return;
        cancel(s);
        s.closed = true;
        s.reader?.cancel().catch(()=>{});
        s.data = s.track = null;
        s.type = "";
        s.selected = false;
        delete s.tracks[0];
      }
    }
    Object.defineProperty(ImageDecoder,"isTypeSupported",{enumerable:true});
    return {ImageDecoder:tag(ImageDecoder,"ImageDecoder"),ImageTrack:tag(ImageTrack,"ImageTrack"),
      ImageTrackList:tag(ImageTrackList,"ImageTrackList")};
  }

  // Signaling data is independent of a live peer connection. Parse SDP
  // only into derived attributes. The original string is always signaled.
  function signaling() {
    const str = value => typeof value === "symbol" ? error("Expected a string") : String(value);
    const usv = value => str(value).toWellFormed();
    const text = (v,d="") => v === undefined ? d : str(v);
    const opt = (v,f) => v == null ? null : f(v);
    const ushort = v => +v & 65535;
    function attributes(ctor,names) {
      const kind = ctor.name;
      for (const name of names) {
        const descriptor = {get [name]() { return get(this,kind).meta[name]; }};
        Object.defineProperty(ctor.prototype,name,Object.getOwnPropertyDescriptor(descriptor,name));
      }
      return tag(ctor,ctor.name);
    }
    class RTCSessionDescription {
      constructor(init) {
        dict(init);
        const sdp = text(init.sdp);
        const type = choice(init.type,["offer","answer","pranswer","rollback"]);
        states.set(this,{kind:"RTCSessionDescription",meta:{type,sdp}});
      }
      toJSON() { return {...get(this,"RTCSessionDescription").meta}; }
    }
    attributes(RTCSessionDescription,["type","sdp"]);

    // RFC 8839 section 5.1 and RFC 6544 section 4.5. Extended attributes
    // are pairs of tokens and follow all transport-specific attributes.
    function address(s) {
      if (s.includes(":")) {
        if (!/^[0-9A-Fa-f:.]+$/.test(s)) return false;
        try { new URL("http://["+s+"]/"); return true; } catch { return false; }
      }
      if (/^[0-9.]+$/.test(s)) {
        const parts = s.split(".");
        return parts.length === 4 && parts.every(p=>/^[0-9]{1,3}$/.test(p) && +p <= 255);
      }
      return s.length <= 254 && s.replace(/\.$/,"").split(".").every(
        p=>/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/i.test(p));
    }
    const port = s => /^[0-9]{1,5}$/.test(s) && +s <= 65535;
    function parseCandidate(raw) {
      if (!/^candidate:[A-Za-z0-9+/]{1,32} /i.test(raw) || /[\0\t\r\n]/.test(raw)) return;
      const parts = raw.split(" ");
      if (parts.length < 8 || parts.length % 2 || parts.includes("")) return;
      const [prefix,component,transport,priority,host,p,typ,kind] = parts;
      const protocol = transport.toLowerCase(), type = kind.toLowerCase();
      if (!/^\d{1,3}$/.test(component) || +component < 1 || +component > 256 ||
          !/^\d{1,10}$/.test(priority) || +priority < 1 || +priority > 2147483647 ||
          !["tcp","udp"].includes(protocol) || !address(host) || !port(p) ||
          typ.toLowerCase() !== "typ" || !["host","srflx","prflx","relay"].includes(type)) return;
      let i = 8, relatedAddress = null, relatedPort = null, tcpType = null;
      if (type !== "host") {
        if (parts[i++]?.toLowerCase() !== "raddr" || !address(parts[i])) return;
        relatedAddress = parts[i++];
        if (parts[i++]?.toLowerCase() !== "rport" || !port(parts[i])) return;
        relatedPort = +parts[i++];
      }
      if (protocol === "tcp" && (type !== "relay" || parts[i]?.toLowerCase() === "tcptype")) {
        if (parts[i++]?.toLowerCase() !== "tcptype") return;
        tcpType = parts[i++].toLowerCase();
        if (!["active","passive","so"].includes(tcpType)) return;
      }
      return {foundation:prefix.slice(10),component:[null,"rtp","rtcp"][+component] ?? null,
        protocol,priority:+priority,address:host,port:+p,type,tcpType,relatedAddress,relatedPort};
    }
    const derived = ["foundation","component","protocol","priority","address","port","type",
      "tcpType","relatedAddress","relatedPort"];
    class RTCIceCandidate {
      constructor(options={}) {
        const init = dict(options ?? {});
        const candidate = text(init.candidate);
        const relayProtocol = opt(init.relayProtocol,v=>choice(v,["udp","tcp","tls"]));
        const sdpMLineIndex = opt(init.sdpMLineIndex,ushort);
        const sdpMid = opt(init.sdpMid,str);
        const url = opt(init.url,usv);
        const usernameFragment = opt(init.usernameFragment,str);
        if (sdpMid === null && sdpMLineIndex === null) error("Missing ICE media identifier");
        const meta = {candidate,sdpMid,sdpMLineIndex,usernameFragment,relayProtocol,url};
        const parsed = parseCandidate(candidate);
        for (const name of derived) meta[name] = parsed?.[name] ?? null;
        states.set(this,{kind:"RTCIceCandidate",meta});
      }
      toJSON() {
        const {candidate,sdpMid,sdpMLineIndex,usernameFragment} = get(this,"RTCIceCandidate").meta;
        return {candidate,sdpMid,sdpMLineIndex,usernameFragment};
      }
    }
    attributes(RTCIceCandidate,["candidate","sdpMid","sdpMLineIndex",...derived,"usernameFragment","relayProtocol","url"]);

    class RTCError extends DOMException {
      constructor(init,message="") {
        dict(init);
        const errorDetail = choice(init.errorDetail,["data-channel-failure","dtls-failure","fingerprint-failure",
          "sctp-failure","sdp-syntax-error","hardware-encoder-not-available","hardware-encoder-error"]);
        const signed = v => v === undefined ? null : +v|0;
        const unsigned = v => v === undefined ? null : +v>>>0;
        const meta = {errorDetail,receivedAlert:unsigned(init.receivedAlert),sctpCauseCode:signed(init.sctpCauseCode),
          sdpLineNumber:signed(init.sdpLineNumber),sentAlert:unsigned(init.sentAlert)};
        super(str(message),"OperationError");
        states.set(this,{kind:"RTCError",meta});
      }
    }
    attributes(RTCError,["errorDetail","sdpLineNumber","sctpCauseCode","receivedAlert","sentAlert"]);
    class RTCErrorEvent extends Event {
      constructor(type,init) {
        const value = dict(init).error;
        get(value,"RTCError");
        super(type,init);
        states.set(this,{kind:"RTCErrorEvent",meta:{error:value}});
      }
    }
    attributes(RTCErrorEvent,["error"]);
    class RTCPeerConnectionIceEvent extends Event {
      constructor(type,init={}) {
        if (!arguments.length) error("Missing event type");
        const options = dict(init ?? {});
        const candidate = options.candidate ?? null;
        if (candidate !== null) get(candidate,"RTCIceCandidate");
        const url = options.url === undefined ? null : usv(options.url);
        super(type,options);
        states.set(this,{kind:"RTCPeerConnectionIceEvent",meta:{candidate,url}});
      }
    }
    attributes(RTCPeerConnectionIceEvent,["candidate","url"]);
    class RTCPeerConnectionIceErrorEvent extends Event {
      constructor(type,init) {
        dict(init);
        const address = opt(init.address,str), code = init.errorCode;
        if (code === undefined) error("Missing ICE error code");
        const meta = {address,errorCode:ushort(code),errorText:usv(text(init.errorText)),
          port:opt(init.port,ushort),url:usv(text(init.url))};
        super(type,init);
        states.set(this,{kind:"RTCPeerConnectionIceErrorEvent",meta});
      }
    }
    attributes(RTCPeerConnectionIceErrorEvent,["address","port","url","errorCode","errorText"]);
    class RTCDTMFToneChangeEvent extends Event {
      constructor(type,init={}) {
        if (!arguments.length) error("Missing event type");
        const options = dict(init ?? {});
        const tone = text(options.tone);
        super(type,options);
        states.set(this,{kind:"RTCDTMFToneChangeEvent",meta:{tone}});
      }
    }
    attributes(RTCDTMFToneChangeEvent,["tone"]);

    // WebIDL converts the whole dictionary before setConfiguration checks
    // the connection state. No caller-owned sequences survive conversion.
    function sequence(value,convert) {
      if (value === undefined) return [];
      if (Object(value) !== value) error("Expected an iterable object");
      const result = [];
      for (const entry of value) result.push(convert(entry));
      return result;
    }
    function server(value) {
      const {credential,urls,username} = dict(value);
      if (urls === undefined) error("Missing ICE server URLs");
      const list = Object(urls) === urls && urls[Symbol.iterator] != null
        ? sequence(urls,usv) : [usv(urls)];
      const result = {urls:list};
      if (credential !== undefined) result.credential = str(credential);
      if (username !== undefined) result.username = str(username);
      return result;
    }
    function configuration(value) {
      const {bundlePolicy="balanced",certificates,iceCandidatePoolSize=0,
        iceServers,iceTransportPolicy="all",rtcpMuxPolicy="require"} = dict(value ?? {});
      return {
        bundlePolicy:choice(bundlePolicy,["balanced","max-compat","max-bundle"]),
        certificates:sequence(certificates,c => { get(c,"RTCCertificate"); return c; }),
        iceCandidatePoolSize:integer(iceCandidatePoolSize,0,255),
        iceServers:sequence(iceServers,server),
        iceTransportPolicy:choice(iceTransportPolicy,["all","relay"]),
        rtcpMuxPolicy:choice(rtcpMuxPolicy,["require"])
      };
    }
    function fail(name,message) { throw new DOMException(message,name); }
    const octets = value => new TextEncoder().encode(value).byteLength;
    function validateServers(servers) {
      // RFC 7064 / 7065 use opaque URIs. URL's generic authority parser
      // permits userinfo, paths and fragments that ICE must reject.
      for (const {urls,username,credential} of servers) {
        if (!urls.length) fail("SyntaxError","Empty ICE server list");
        for (const uri of urls) {
          const parts = /^(stuns?|turns?):(\[[\da-f:.]+\]|[^:/\\?#@\s[\]]+)(?::(\d+))?(?:\?transport=(udp|tcp))?$/i.exec(uri);
          if (!parts) fail("SyntaxError","Invalid ICE server URI");
          const [,scheme,host,number,transport] = parts;
          const turn = /^turn/i.test(scheme);
          const literal = host.startsWith("[");
          if (!(literal ? host.includes(":") && address(host.slice(1,-1)) : address(host)) ||
              (number !== undefined && !port(number)) || (!turn && transport))
            fail("SyntaxError","Invalid ICE server address");
          if (turn && (username === undefined || !credential || octets(username) > 509))
            fail("InvalidAccessError","Invalid TURN credentials");
        }
      }
    }
    function handlers(ctor,names) {
      const kind = ctor.name;
      for (const type of names) {
        const key = "on"+type;
        const property = {
          get [key]() { return get(this,kind).handlers.get(type)?.fn ?? null; },
          set [key](fn) {
            const map = get(this,kind).handlers, old = map.get(type);
            if (typeof fn !== "function") {
              if (old) this.removeEventListener(type,old.listener);
              map.delete(type);
            } else if (old) old.fn = fn;
            else {
              const slot = {fn,listener:event => slot.fn.call(this,event)};
              map.set(type,slot);
              this.addEventListener(type,slot.listener);
            }
          }
        };
        Object.defineProperty(ctor.prototype,key,Object.getOwnPropertyDescriptor(property,key));
      }
    }
    const token = {};
    const channelState = dc => get(dc,"RTCDataChannel");
    function closeChannel(dc) {
      const state = channelState(dc);
      if (state.meta.readyState !== "connecting" && state.meta.readyState !== "open") return;
      state.meta.readyState = "closing";
      setTimeout(() => {
        if (state.meta.readyState !== "closing") return;
        state.meta.readyState = "closed";
        state.channels.delete(dc);
        dc.dispatchEvent(new Event("close"));
      },0);
    }
    class RTCDataChannel extends EventTarget {
      constructor(key=undefined,channels,meta) {
        if (key !== token) error("Illegal constructor");
        super();
        states.set(this,{kind:"RTCDataChannel",channels,meta,handlers:new Map(),
          binaryType:"arraybuffer",threshold:0});
      }
      get binaryType() { return channelState(this).binaryType; }
      set binaryType(value) {
        const state = channelState(this), type = str(value);
        if (type === "arraybuffer" || type === "blob") state.binaryType = type;
      }
      get bufferedAmountLowThreshold() { return channelState(this).threshold; }
      set bufferedAmountLowThreshold(value) { channelState(this).threshold = integer(value); }
      close() { closeChannel(this); }
      send(data) {
        const {meta} = channelState(this);
        if (!arguments.length) error("Missing data");
        if (!isView(data) && !(data instanceof ArrayBuffer) && !(data instanceof Blob)) usv(data);
        if (meta.readyState !== "open") fail("InvalidStateError","Data channel is not open");
        fail("NetworkError","SCTP transport unavailable");
      }
    }
    attributes(RTCDataChannel,["label","ordered","maxPacketLifeTime","maxRetransmits","protocol",
      "negotiated","id","readyState","bufferedAmount"]);
    handlers(RTCDataChannel,["open","bufferedamountlow","error","closing","close","message"]);
    class RTCDataChannelEvent extends Event {
      constructor(type,init) {
        const {channel} = dict(init);
        channelState(channel);
        super(type,init);
        states.set(this,{kind:"RTCDataChannelEvent",meta:{channel}});
      }
    }
    attributes(RTCDataChannelEvent,["channel"]);

    const connection = pc => get(pc,"RTCPeerConnection");
    function active(state) {
      if (state.meta.signalingState === "closed") fail("InvalidStateError","Connection is closed");
    }
    function negotiation(pc,state) {
      if (state.pending) return;
      state.pending = true;
      setTimeout(() => {
        state.pending = false;
        if (state.meta.signalingState !== "stable" || state.needed ||
            (!state.restart && !state.channels.size)) return;
        state.needed = true;
        pc.dispatchEvent(new Event("negotiationneeded"));
      },0);
    }
    // Pre-negotiation state only. Never advertise an established transport
    // or accept data unless a negotiated SCTP association is available.
    class RTCPeerConnection extends EventTarget {
      constructor(options={}) {
        const config = configuration(options);
        validateServers(config.iceServers);
        super();
        const meta = {localDescription:null,currentLocalDescription:null,pendingLocalDescription:null,
          remoteDescription:null,currentRemoteDescription:null,pendingRemoteDescription:null,
          signalingState:"stable",iceGatheringState:"new",iceConnectionState:"new",
          connectionState:"new",canTrickleIceCandidates:null,sctp:null};
        states.set(this,{kind:"RTCPeerConnection",meta,config,channels:new Set(),handlers:new Map()});
      }
      getConfiguration() {
        const {config} = connection(this);
        return {...config,certificates:[...config.certificates],
          iceServers:config.iceServers.map(s => ({...s,urls:[...s.urls]}))};
      }
      setConfiguration(options={}) {
        const state = connection(this), next = configuration(options);
        active(state);
        const old = state.config;
        if (next.bundlePolicy !== old.bundlePolicy || next.rtcpMuxPolicy !== old.rtcpMuxPolicy ||
            (state.meta.localDescription && next.iceCandidatePoolSize !== old.iceCandidatePoolSize))
          fail("InvalidModificationError","Cannot change the connection policy");
        validateServers(next.iceServers);
        state.config = next;
      }
      createDataChannel(label,options={}) {
        const state = connection(this);
        if (!arguments.length) error("Missing data channel label");
        label = usv(label);
        const {id,maxPacketLifeTime,maxRetransmits,negotiated=false,ordered=true,protocol=""} = dict(options ?? {});
        const limit = n => n === undefined ? null : integer(n,0,65535);
        const meta = {label,id:limit(id),maxPacketLifeTime:limit(maxPacketLifeTime),
          maxRetransmits:limit(maxRetransmits),negotiated:!!negotiated,ordered:!!ordered,
          protocol:usv(protocol),readyState:"connecting",bufferedAmount:0};
        active(state);
        if (!meta.negotiated) meta.id = null;
        if (octets(label) > 65535 || octets(meta.protocol) > 65535 ||
            (meta.negotiated && meta.id === null) || meta.id === 65535 ||
            (meta.maxPacketLifeTime !== null && meta.maxRetransmits !== null))
          error("Invalid data channel parameters");
        if (meta.id !== null) {
          for (const other of state.channels)
            if (channelState(other).meta.id === meta.id) fail("OperationError","Channel ID already in use");
        }
        const dc = new RTCDataChannel(token,state.channels,meta);
        state.channels.add(dc);
        negotiation(this,state);
        return dc;
      }
      restartIce() {
        const state = connection(this);
        state.restart = true;
        negotiation(this,state);
      }
      close() {
        const {meta,channels} = connection(this);
        if (meta.signalingState === "closed") return;
        meta.signalingState = meta.iceConnectionState = meta.connectionState = "closed";
        for (const dc of channels) closeChannel(dc);
      }
    }
    attributes(RTCPeerConnection,["localDescription","currentLocalDescription","pendingLocalDescription",
      "remoteDescription","currentRemoteDescription","pendingRemoteDescription","signalingState",
      "iceGatheringState","iceConnectionState","connectionState","canTrickleIceCandidates","sctp"]);
    handlers(RTCPeerConnection,["negotiationneeded","icecandidate","icecandidateerror","signalingstatechange",
      "iceconnectionstatechange","icegatheringstatechange","connectionstatechange","track","datachannel"]);
    return {RTCPeerConnection,RTCDataChannel,RTCDataChannelEvent,RTCIceCandidate,
RTCSessionDescription,RTCError,RTCErrorEvent,
      RTCPeerConnectionIceEvent,RTCPeerConnectionIceErrorEvent,RTCDTMFToneChangeEvent};
  }

  const api = {...constructors,codec,tools};
  // Avoid creating codecs or touching EventTarget for unrelated media globals.
  function family(keys,create,windowOnly=false) {
    let interfaces;
    for (const key of keys) Object.defineProperty(api,key,{get() {
      if (windowOnly ? !windowRealm :
          (!secure || (!windowRealm && typeof DedicatedWorkerGlobalScope === "undefined"))) return undefined;
      return (interfaces ??= create())[key];
    }});
  }
  family(["AudioDecoder","AudioEncoder","VideoDecoder","VideoEncoder"],codecs);
  family(["ImageDecoder","ImageTrack","ImageTrackList"],images);
  family(["RTCPeerConnection","RTCDataChannel","RTCDataChannelEvent",
    "RTCIceCandidate","RTCSessionDescription","RTCError","RTCErrorEvent",
    "RTCPeerConnectionIceEvent","RTCPeerConnectionIceErrorEvent","RTCDTMFToneChangeEvent"],signaling,true);
  return api;
};
