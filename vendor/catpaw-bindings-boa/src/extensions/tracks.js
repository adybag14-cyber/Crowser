((trackLoading) => {
  "use strict";
  const key = Symbol(), tracks = new WeakMap(), elements = new WeakMap();
  const cueInfo = new WeakMap(), lists = new WeakMap(), changes = new WeakSet();
  const fail = name => { throw new DOMException(name, name); };
  const number = value => {
    const n = +value;
    if (!Number.isFinite(n)) throw new TypeError("A finite time is required");
    return n;
  };
  const index = key => typeof key === "string" && /^(0|[1-9]\d*)$/.test(key);
  function events(proto, names) {
    for (const name of names) {
      const handlers = new WeakMap();
      Object.defineProperty(proto, "on"+name, {
        configurable:true, enumerable:true,
        get(){return handlers.get(this) || null;},
        set(fn){
          const prev=handlers.get(this);
          if(prev)this.removeEventListener(name,prev);
          handlers.delete(this);
          if(typeof fn==="function"){
            handlers.set(this,fn);
            this.addEventListener(name,fn);
          }
        }
      });
    }
  }
  class TrackEvent extends Event {
    constructor(type, init={}) {
      if (!arguments.length) throw new TypeError("Event type is required");
      super(type,init);
      if (init?.track != null && !(init.track instanceof TextTrack))
        throw new TypeError("Expected a text track");
      Object.defineProperty(this,"track",{value:init?.track ?? null,enumerable:true});
    }
  }
  class TextTrackCue extends EventTarget {
    constructor(token) {
      if (token!==key) throw new TypeError("Illegal constructor");
      super();
    }
    get track(){return cueInfo.get(this).owner;}
    get id(){return cueInfo.get(this).id;}
    set id(v){cueInfo.get(this).id=String(v);}
    get startTime(){return cueInfo.get(this).start;}
    set startTime(v){cueInfo.get(this).start=number(v);resort(this.track);}
    get endTime(){return cueInfo.get(this).end;}
    set endTime(v){cueInfo.get(this).end=number(v);resort(this.track);}
    get pauseOnExit(){return cueInfo.get(this).pause;}
    set pauseOnExit(v){cueInfo.get(this).pause=!!v;}
  }
  events(TextTrackCue.prototype,["enter","exit"]);
  class VTTCue extends TextTrackCue {
    constructor(start,end,text) {
      if(arguments.length<3)throw new TypeError("Expected start, end and text");
      super(key);
      cueInfo.set(this,{owner:null,id:"",start:number(start),end:number(end),pause:false,
        text:String(text),region:null,vertical:"",snapToLines:true,line:"auto",lineAlign:"start",
        position:"auto",positionAlign:"auto",size:100,align:"center",order:0});
    }
    getCueAsHTML(){return fragment(this.text);}
  }
  const regionInfo = new WeakMap();
  class VTTRegion {
    constructor(){
      regionInfo.set(this,{id:"",width:100,lines:3,regionAnchorX:0,regionAnchorY:100,
        viewportAnchorX:0,viewportAnchorY:100,scroll:""});
    }
  }
  function property(ctor, state, name, convert){
    Object.defineProperty(ctor.prototype, name, {
      enumerable:true,configurable:true,
      get(){return state.get(this)[name];},
      set(value){
        const result=convert(value);
        if(result!==undefined)state.get(this)[name]=result;
      }
    });
  }
  const choice=(...allowed)=>v=>{const s=String(v);return allowed.includes(s)?s:undefined;};
  const percentage=v=>{const n=number(v);if(n<0||n>100)fail("IndexSizeError");return n;};
  for(const [name,convert] of Object.entries({
    text:String,snapToLines:Boolean,vertical:choice("","rl","lr"),
    line:v=>v==="auto"?v:number(v),lineAlign:choice("start","center","end"),
    position:v=>v==="auto"?v:percentage(v),
    positionAlign:choice("line-left","center","line-right","auto"),size:percentage,
    align:choice("start","center","end","left","right"),
    region:v=>{if(v!=null&&!regionInfo.has(v)) throw new TypeError("Expected a VTTRegion");return v??null;}
  }))property(VTTCue,cueInfo,name,convert);
  for(const [name,convert] of Object.entries({
    id:String, width:percentage,lines:v=>number(v)>>>0,
    regionAnchorX:percentage,regionAnchorY:percentage,
    viewportAnchorX:percentage,viewportAnchorY:percentage,scroll:choice("","up")
  }))property(VTTRegion,regionInfo,name,convert);

  class TextTrackCueList {
    constructor(token, getItems) {
      if (token!==key) throw new TypeError("Illegal constructor");
      const proxy = new Proxy(this, {
        get(target,k,receiver){
          return index(k)?getItems()[+k]:Reflect.get(target,k,receiver);
        },
        has(target,k){return index(k)?+k<getItems().length:Reflect.has(target,k);},
        set(target,k,v,receiver){return !index(k)&&Reflect.set(target,k,v,receiver);},
        ownKeys(target){return getItems().map((_,i)=>String(i)).concat(Reflect.ownKeys(target));},
        getOwnPropertyDescriptor(target,k){
          if(index(k)&&+k<getItems().length)return {enumerable:true,configurable:true,value:getItems()[+k]};
          return Reflect.getOwnPropertyDescriptor(target,k);
        }
      });
      lists.set(proxy,getItems);
      return proxy;
    }
    get length(){return lists.get(this)().length;}
    getCueById(id) {
      if(!arguments.length) throw new TypeError("An id is required");
      const name=String(id);
      return name===""?null:lists.get(this)().find(c=>c.id===name)??null;
    }
    [Symbol.iterator](){return lists.get(this)()[Symbol.iterator]();}
  }
  for (const ctor of [TrackEvent, TextTrackCue, TextTrackCueList, VTTCue, VTTRegion])
    Object.defineProperty(ctor.prototype,Symbol.toStringTag,{value:ctor.name,configurable:true});

  function state(track) {
    let data=tracks.get(track);
    if (!data) {
      data={items:[],active:[],serial:0,request:0,media:null,element:null};
      data.all=new TextTrackCueList(key,()=>data.items);
      data.current=new TextTrackCueList(key,()=>data.active);
      tracks.set(track,data);
    }
    return data;
  }
  function resort(track) {
    if(!track)return;
    state(track).items.sort((a,b)=>a.startTime-b.startTime || b.endTime-a.endTime ||
      cueInfo.get(a).order-cueInfo.get(b).order);
  }
  function addCue(track,cue){
    if (!cueInfo.has(cue))throw new TypeError("Expected a text track cue");
    const info=cueInfo.get(cue);
    if (info.owner)removeCue(info.owner,cue);
    const data=state(track);
    info.owner=track;
    info.order=++data.serial;
    data.items.push(cue);
    resort(track);
  }
  function removeCue(track,cue){
    if(!cueInfo.has(cue))throw new TypeError("Expected a text track cue");
    const data=state(track),pos=data.items.indexOf(cue);
    if(pos<0)fail("NotFoundError");
    data.items.splice(pos,1);
    data.active=data.active.filter(c=>c!==cue);
    cueInfo.get(cue).owner=null;
  }
  function clear(data) {
    for(const cue of data.items)cueInfo.get(cue).owner=null;
    data.active=[];
    data.items=[];
  }
  function seek(track,time,moving=false) {
    const data=state(track);
    const previous=data.last??0;
    data.last=time;
    if(track.mode==="disabled")return;
    const was=data.active;
    const now=data.items.filter(c=>c.startTime<=time&&time<c.endTime);
    const events=[];
    for(const c of was)if(!now.includes(c))events.push([c.endTime,c,"exit"]);
    for(const c of now)if(!was.includes(c))events.push([c.startTime,c,"enter"]);
    if(moving && time>previous) {
      // A cue can begin and end between two playback ticks. A seek
      // jumps over such cues without visiting their active interval.
      for(const c of data.items) {
        if(c.startTime<=previous||c.startTime>time||c.endTime>time||now.includes(c)||was.includes(c))continue;
        events.push([c.startTime,c,"enter"],[Math.max(c.startTime,c.endTime),c,"exit"]);
      }
    }
    if(!events.length)return;
    data.active=now;
    if(moving && events.some(([,cue,type])=>type==="exit" && cue.pauseOnExit))data.media?.pause();
    events.sort((a,b)=>a[0]-b[0]||data.items.indexOf(a[1])-data.items.indexOf(b[1]));
    setTimeout(()=>{
      for(const [,cue,type] of events)cue.dispatchEvent(new Event(type));
      track.dispatchEvent(new Event("cuechange"));
      data.element?.dispatchEvent(new Event("cuechange"));
    },0);
  }

  function timestamp(text) {
    const m=/^(?:(\d{2,}):)?([0-5]\d):([0-5]\d)\.(\d{3})$/.exec(text);
    if(!m)return NaN;
    return Number(m[1]||0)*3600+Number(m[2])*60+Number(m[3])+Number(m[4])/1000;
  }
  function fragment(source) {
    const result=document.createDocumentFragment();
    // Build inert WebVTT nodes directly, never feed a cue to the HTML parser.
    if(source===""){result.appendChild(document.createTextNode(""));return result;}
    let current=result;
    const kinds=new WeakMap(),entities={amp:"&",lt:"<",gt:">",nbsp:"\u00a0",lrm:"\u200e",rlm:"\u200f"};
    for (const part of source.match(/<[^>]*>?|[^<]+/g)||[]) {
      if(!part.startsWith("<")) {
        current.appendChild(document.createTextNode(part.replace(/&(amp|lt|gt|nbsp|lrm|rlm);/g,(_,k)=>entities[k])));
        continue;
      }
      const raw=part.slice(1,part.endsWith(">")?-1:undefined);
      if(raw[0]==="/"){
        if(raw==="/ruby"&&kinds.get(current)==="rt")current=current.parentNode;
        if(kinds.get(current)===raw.slice(1))current=current.parentNode;
        continue;
      }
      const time=timestamp(raw);
      if(Number.isFinite(time)){
        current.appendChild(document.createProcessingInstruction("timestamp",raw.split(":").length===2?"00:"+raw:raw));
        continue;
      }
      const [token,...rest]=raw.split(/[ \t\n]+/), [kind,...classes]=token.split(".");
      if(!["b","i","u","ruby","rt","v","c","lang"].includes(kind))continue;
      if(kind==="rt"&&kinds.get(current)!=="ruby")continue;
      const el=document.createElement(["v","lang","c"].includes(kind)?"span":kind);
      if(classes.length)el.className=classes.join(" ");
      if(kind==="v")el.title=rest.join(" ");
      if(kind==="lang")el.lang=rest.join(" ");
      current.appendChild(el);kinds.set(el,kind);current=el;
    }
    return result;
  }
  function parseVtt(source) {
    const input=source.replace(/^\uFEFF/,"").replace(/\r\n?/g,"\n")
      .replace(/\0/g,"\uFFFD").split("\n");
    if(!/^WEBVTT(?:[ \t].*)?$/.test(input[0]))throw new TypeError("Invalid WebVTT signature");
    // Recover at a new timing line even when the preceding cue, comment
    // or file header was missing its trailing blank line.
    const blocks=[];
    let header=true,current=[],timed=false;
    const flush=()=>{
      if(current.length)blocks.push(current);
      current=[];timed=false;
    };
    for(let i=1;i<input.length;++i){
      const line=input[i];
      if(line===""){flush();header=false;continue;}
      if(line.includes("-->")){
        if(header||timed||current.length>1||/^(?:NOTE|STYLE|REGION)(?:[ \t]|$)/.test(current[0]??""))flush();
        header=false;
        timed=true;
      }
      if(!header)current.push(line);
    }
    flush();
    const cues=[],regions=new Map();
    const percent=s=>/^(?:\d+(?:\.\d+)?)%$/.test(s)?parseFloat(s):NaN;
    for(const lines of blocks) {
      if(!lines[0]||/^NOTE(?:[ \t]|$)/.test(lines[0])||lines[0]==="STYLE")continue;
      if(lines[0]==="REGION"){
        const region=new VTTRegion();
        for(const line of lines.slice(1)){
          const [key,value]=line.split(":");
          if(!value)continue;
          try{
            if(key==="id")region.id=value;
            if(key==="width")region.width=percent(value);
            if(key==="lines"&&/^\d+$/.test(value))region.lines=Number(value);
            if(key==="scroll")region.scroll=value;
            if(key==="regionanchor"||key==="viewportanchor"){
              const [x,y]=value.split(",").map(percent);
              const field=key==="regionanchor"?"regionAnchor":"viewportAnchor";
              region[field+"X"]=x;region[field+"Y"]=y;
            }
          }catch{}
        }
        if(region.id)regions.set(region.id,region);
        continue;
      }
      const id=lines[0].includes("-->")?"":lines.shift();
      const interval=/^[ \t\f]*(\S+?)[ \t\f]*-->[ \t\f]*(\S+)(.*)$/.exec(lines.shift()||"");
      if(!interval)continue;
      const begin=timestamp(interval[1]),end=timestamp(interval[2]);
      if(!Number.isFinite(begin)||!Number.isFinite(end))continue;
      const cue=new VTTCue(begin,end,lines.join("\n"));cue.id=id;
      for(const setting of interval[3].trim().split(/[ \t]+/)) {
        const [name,body]=setting.split(":");
        if(!body)continue;
        const [part,alignment]=body.split(",");
        try {
          if(name==="size")cue.size=percent(part);
          if(name==="align")cue.align=part;
          if(name==="vertical")cue.vertical=part;
          if(name==="region")cue.region=regions.get(part)||null;
          if(name==="line"){
            const relative=part.endsWith("%");
            const n=relative?percentage(percent(part)):/^-?\d+$/.test(part)?Number(part):NaN;
            if(Number.isFinite(n)){cue.line=n;cue.snapToLines=!relative;}
            if(alignment)cue.lineAlign=alignment;
          }
          if(name==="position"){
            cue.position=percent(part);
            if(alignment)cue.positionAlign=alignment;
          }
        } catch { /* Ignore a malformed cue setting, retaining other settings. */ }
      }
      cues.push(cue);
    }
    return cues;
  }
  function reload(track, reset) {
    const data=state(track), el=data.element;
    if(!el)return;
    const source=el.getAttribute("src");
    const url=source===null?null:source===""?"":el.src;
    if(reset && url!==null && url===data.url && data.media)return;
    if(reset) {
      if(data.waiting){trackLoading(data.waiting,el,false);data.waiting=null;}
      data.request++;
      if(data.controller) {
        data.controller.abort();
        setTimeout(()=>el.dispatchEvent(new Event("error")),0);
      }
      data.controller=null;
      data.url=null;
      elements.set(el,0);
      clear(data);
    }
    if(!data.media||track.mode==="disabled"||url===null)return;
    if(data.url===url)return;
    data.url=url;
    const serial=++data.request;
    data.waiting=data.media;
    trackLoading(data.media,el,true);
    // Resolve local blob URLs while the registration is still live.
    const controller=new AbortController();
    const blob=url.startsWith("blob:")?fetch(url,{signal:controller.signal}):null;
    if(blob)blob.catch(()=>{});
    queueMicrotask(async()=>{
      if(serial!==data.request||!data.media)return;
      data.controller=controller;
      elements.set(el,1);
      let ok=false;
      try {
        if(!url)throw new TypeError("Empty track source");
        const attr=data.media.getAttribute("crossorigin");
        const response=await (blob??fetch(url,{mode:attr===null?"same-origin":"cors",
          credentials:attr?.toLowerCase()==="use-credentials"?"include":"same-origin",
          signal:controller.signal}));
        if(!response.ok)throw new TypeError("Track request failed");
        const cues=parseVtt(await response.text());
        if(serial!==data.request)return;
        for(const cue of cues){
          const info=cueInfo.get(cue);info.owner=track;info.order=++data.serial;
          data.items.push(cue);
        }
        resort(track);
        ok=true;
      } catch { /* Track failures are delivered as an event. */ }
      if(serial!==data.request)return;
      data.controller=null;
      elements.set(el,ok?2:3);
      setTimeout(()=>{
        if(serial!==data.request)return;
        try {el.dispatchEvent(new Event(ok?"load":"error"));}
        finally {
          if(serial===data.request&&data.waiting) {
            trackLoading(data.waiting,el,false);
            data.waiting=null;
          }
        }
      },0);
    });
  }
  function update(action,track,media,element,list) {
    if(action==="seek"||action==="advance"||action==="empty") {
      for(const t of Array.from(track.textTracks)) {
        if(action==="empty"){state(t).active=[];state(t).last=0;}
        else seek(t,media,action==="advance");
      }
      return;
    }
    const data=state(track);
    data.media=action==="removetrack"?null:media;
    data.element=element;
    if(action==="addtrack"||action==="removetrack") {
      setTimeout(()=>list.dispatchEvent(new TrackEvent(action,{track})),0);
    } else if(action==="change" && list && !changes.has(list)) {
      changes.add(list);
      setTimeout(()=>{changes.delete(list);list.dispatchEvent(new Event("change"));},0);
    }
    if(track.mode==="disabled")data.active=[];
    reload(track,action==="src"||action==="removetrack");
  }
  const cues=track=>track.mode==="disabled"?null:state(track).all;
  const activeCues=track=>track.mode==="disabled"?null:state(track).current;
  const ready=element=>elements.get(element)||0;
  return {VTTCue,VTTRegion,TextTrackCue,TextTrackCueList,TrackEvent,update,ready,cues,activeCues,addCue,removeCue};
})
