(tools,canvas,render) => {
  "use strict";
  const {bytes,acquire,transfers,integer,choice,time,error,failed,tag,VideoColorSpace}=tools;
  const states=new WeakMap();
  const MAX=67108864;
  const invalid=()=>{throw new DOMException("Video frame is closed or unavailable","InvalidStateError")};
  const unsupported=()=>{throw new DOMException("Unsupported frame conversion","NotSupportedError")};
  const rgb=["RGBA","RGBX","BGRA","BGRX"];
  const formats=Object.create(null);
  // Each plane records the footprint of a single sample in luma pixels
  // and its storage size. Partial chroma samples are rounded up.
  for(const format of rgb) formats[format]=[[1,1,4]];
  formats.NV12=[[1,1,1],[2,2,2]];
  for(const family of ["I420","I422","I444"]){
    for(const alpha of ["","A"])for(const bits of ["","P10","P12"]){
      const b=bits?2:1, chroma=[family==="I444"?1:2,family==="I420"?2:1,b];
      const planes=[[1,1,b],chroma,chroma];
      if(alpha)planes.push([1,1,b]);
      formats[family+alpha+bits]=planes;
    }
  }
  const allFormats=Object.keys(formats);
  const handle=value=>states.get(value)??error("Invalid VideoFrame receiver");
  const live=value=>{
    const s=handle(value);
    if(!s.data)invalid();
    return s;
  };
  const dictionaries=obj=>{
    if(obj!=null&&Object(obj)!==obj)error("Expected an options dictionary");
    return obj??{};
  };
  function rect(format,raw,full,fallback){
    if(raw===undefined)return {...fallback};
    const input=dictionaries(raw);
    const out={};
    for(const key of ["x","y","width","height"]){
      const field=input[key],v=field===undefined?0:+field;
      if(!Number.isFinite(v)||v<0||v>4294967295)error("Invalid video rectangle");
      out[key]=Math.trunc(v);
    }
    if(!out.width||!out.height||out.x+out.width>full.width||out.y+out.height>full.height)
      error("Video rectangle outside coded image");
    for(const [dx,dy] of formats[format]){
      if(out.x%dx || out.y%dy)error("Unaligned video rectangle");
    }
    return out;
  }

  function layout(format,region,provided){
    const planes=formats[format];
    const specs=provided===undefined?null:[...provided];
    if(specs && specs.length!==planes.length)error("Invalid number of planes");
    let size=0;
    const rows=planes.map(([dx,dy,b],i)=>{
      const width=Math.ceil(region.width/dx)*b;
      const height=Math.ceil(region.height/dy);
      const offset=specs?integer(specs[i].offset):size;
      const stride=specs?integer(specs[i].stride):width;
      const end=offset+stride*height;
      if(stride<width || end>4294967295)error("Invalid plane size");
      size=Math.max(size,end);
      return {offset,stride,width,height,end,dx,dy,b};
    });
    for(let i=0;i<rows.length;i++)for(let j=0;j<i;j++){
      if(rows[i].offset<rows[j].end && rows[j].offset<rows[i].end)error("Overlapping planes");
    }
    return {size,rows};
  }

  const colorRGB={primaries:"bt709",transfer:"iec61966-2-1",matrix:"rgb",fullRange:true};
  const colorYUV={primaries:"bt709",transfer:"bt709",matrix:"bt709",fullRange:false};
  function orientation(init,base,visible){
    const angle=init.rotation;
    const degrees=angle===undefined?0:+angle;
    if(!Number.isFinite(degrees))error("Invalid rotation");
    // Reduce the finite angle before division. Huge inputs otherwise lose the low turns.
    const add=(Math.round((degrees%360)/90)%4+4)%4*90;
    const rotation=((base?.rotation??0)+(base?.flip?-add:add)+360)%360;
    const flip=!!base?.flip!==!!init.flip;
    const dw=init.displayWidth,dh=init.displayHeight;
    let displayWidth,displayHeight;
    if(dw!==undefined||dh!==undefined){
      displayWidth=integer(dw,1);displayHeight=integer(dh,1);
    }else{
      const prev=base?.visible??visible;
      const scaleX=base?(base.rotation%180===0?base.displayWidth:base.displayHeight)/prev.width:1;
      const scaleY=base?(base.rotation%180===0?base.displayHeight:base.displayWidth)/prev.height:1;
      const w=integer(Math.round(visible.width*scaleX),1);
      const h=integer(Math.round(visible.height*scaleY),1);
      [displayWidth,displayHeight]=rotation%180?[h,w]:[w,h];
    }
    return {displayWidth,displayHeight,rotation,flip};
  }
  function region(width,height){return {x:0,y:0,width,height}}
  const duration=(input,base)=>{
    const v=input.duration;
    return v===undefined?(base?.duration??null):integer(v,0,2**64-2048);
  };
  const full=m=>region(m.codedWidth,m.codedHeight);
  const view=r=>new DOMRectReadOnly(r.x,r.y,r.width,r.height);
  function create(data,meta){
    const out=Object.create(VideoFrame.prototype);
    states.set(out,{data,meta});
    return out;
  }
  function fromBuffer(input,init){
    const format=choice(init.format,allFormats);
    const codedWidth=integer(init.codedWidth,1),codedHeight=integer(init.codedHeight,1);
    const timestamp=time(init.timestamp);
    const length=duration(init);
    const coded=region(codedWidth,codedHeight);
    const visible=rect(format,init.visibleRect,coded,coded);
    const source=layout(format,coded,init.layout);
    if(source.size>MAX)error("Frame exceeds storage limit");
    const settings=orientation(init,null,visible);
    const inputSpace=init.colorSpace;
    const color=new VideoColorSpace(inputSpace??(rgb.includes(format)?colorRGB:colorYUV)).toJSON();
    const list=transfers(init.transfer);
    // Retain only visible bytes for a cropped copy. Offsets always
    // refer to the full coded layout, including padding and input view.
    // A transferred buffer keeps its original, zero-copy representation.
    if(!list.length && (visible.width!==codedWidth || visible.height!==codedHeight)){
      const raw=bytes(input);
      if(raw.byteLength<source.size)error("Insufficient frame storage");
      const target=layout(format,visible);
      const copy=new Uint8Array(target.size);
      for(let i=0;i<target.rows.length;i++){
        const plane=source.rows[i];
        const from={...plane,offset:plane.offset+raw.byteOffset};
        copyRows(copy,target.rows[i],raw.buffer,from,visible.x,visible.y);
      }
      return {data:copy.buffer,meta:{format,codedWidth:visible.width,codedHeight:visible.height,
        visible:region(visible.width,visible.height),source:target,timestamp,duration:length,color,...settings}};
    }
    const data=acquire(input,source.size,list);
    return {data,meta:{format,codedWidth,codedHeight,visible,source,timestamp,
      duration:length,color,...settings}};
  }
  function fromImage(input,init){
    let other=states.get(input);
    let data,base;
    if(other){
      if(!other.data)invalid();
      data=other.data;
      base=other.meta;
    }else{
      const image=canvas("readFrame",input);
      const [width,height,buffer,space]=image;
      const visible=region(width,height);
      const color={...colorRGB,primaries:space==="display-p3"?"smpte432":"bt709"};
      base={format:"RGBA",codedWidth:width,codedHeight:height,visible,color,
         source:layout("RGBA",visible),rotation:0,flip:false,displayWidth:width,displayHeight:height};
      data=buffer;
    }
    const rawTime=init.timestamp;
    const timestamp=rawTime===undefined&&other?base.timestamp:time(rawTime);
    const length=duration(init,base);
    const alpha=init.alpha;
    const opaque=alpha!==undefined&&choice(alpha,["keep","discard"])==="discard";
    let format=base.format;
    if(opaque){
      if(rgb.includes(format))format=format.slice(0,3)+"X";
      else format=format.replace("A","");
    }
    const visible=rect(format,init.visibleRect,full(base),base.visible);
    const settings=orientation(init,base,visible);
    if(other&&!other.data)invalid();
    return {data,meta:{...base,format,timestamp,duration:length,visible,...settings}};
  }
  function plan(value,options){
    const o=dictionaries(options);
    const {data,meta}=live(value);
    const format=o.format;
    const chosen=format===undefined?meta.format:choice(format,allFormats);
    if(format!==undefined&&!rgb.includes(chosen))unsupported();
    const dest=o.colorSpace;
    const space=dest===undefined?"srgb":choice(dest,["srgb","display-p3"]);
    const crop=rect(meta.format,o.rect,full(meta),meta.visible);
    const target=layout(chosen,crop,o.layout);
    if(!live(value).data)invalid();
    return {data,meta,chosen,space,crop,target,convert:format!==undefined};
  }
  function picture(data,m,crop,to,space,orient){
    const size=crop.width*crop.height*4;
    if(size>MAX)throw new RangeError("Converted video frame is too large");
    const result=new ArrayBuffer(size);
    const input=m.source.rows;
    const rotation=orient?m.rotation:0;
    const flip=orient&&m.flip;
    const color=m.color;
    render(data,result,m.format,to,crop.x,crop.y,crop.width,crop.height,
      rotation,flip,color.matrix,color.fullRange,color.primaries,color.transfer,space,
      ...input.flatMap(p=>[p.offset,p.stride]));
    return result;
  }
  function copyRows(out,dst,src,from,x,y){
    const base=from.offset+y/from.dy*from.stride+x/from.dx*from.b;
    if(dst.width===dst.stride && dst.width===from.stride){
      out.set(new Uint8Array(src,base,dst.width*dst.height),dst.offset);
      return;
    }
    for(let i=0;i<dst.height;i++){
      out.set(new Uint8Array(src,base+i*from.stride,dst.width),dst.offset+i*dst.stride);
    }
  }
  class VideoFrame{
    constructor(source,init={}){
      const raw=ArrayBuffer.isView(source)||source instanceof ArrayBuffer||
        (typeof SharedArrayBuffer==="function"&&source instanceof SharedArrayBuffer);
      const options=dictionaries(init);
      const spec=raw?fromBuffer(source,options):fromImage(source,options);
      states.set(this,spec);
    }
    get format(){const s=handle(this);return s.data?s.meta.format:null;}
    get codedWidth(){const s=handle(this);return s.data?s.meta.codedWidth:0;}
    get codedHeight(){const s=handle(this);return s.data?s.meta.codedHeight:0;}
    get codedRect(){const s=handle(this);return s.data?(s.coded??=view(full(s.meta))):null;}
    get visibleRect(){const s=handle(this);return s.data?(s.visible??=view(s.meta.visible)):null;}
    get displayWidth(){const s=handle(this);return s.data?s.meta.displayWidth:0;}
    get displayHeight(){const s=handle(this);return s.data?s.meta.displayHeight:0;}
    get rotation(){const s=handle(this);return s.data?s.meta.rotation:0;}
    get flip(){const s=handle(this);return s.data?s.meta.flip:false;}
    get timestamp(){return handle(this).meta.timestamp;}
    get duration(){return handle(this).meta.duration;}
    get colorSpace(){
      const s=handle(this);
      return s.space??=new VideoColorSpace(s.data?s.meta.color:{});
    }
    metadata(){live(this);return {};}
    allocationSize(options={}){return plan(this,options).target.size;}
    async copyTo(destination,options={}){
      const p=plan(this,options);
      const out=bytes(destination);
      if(out.length<p.target.size)error("Destination is too small");
      if(p.convert||p.chosen.endsWith("X")){
        // X is opaque. Never reveal the unused input byte through copyTo.
        const pixels=picture(p.data,p.meta,p.crop,p.chosen,p.convert?p.space:"raw",false);
        copyRows(out,p.target.rows[0],pixels,{offset:0,dy:1,dx:1,b:4,stride:p.crop.width*4},0,0);
      }else{
        for(let i=0;i<p.target.rows.length;i++){
          copyRows(out,p.target.rows[i],p.data,p.meta.source.rows[i],p.crop.x,p.crop.y);
        }
      }
      return p.target.rows.map(({offset,stride})=>({offset,stride}));
    }
    clone(){const s=live(this);return create(s.data,s.meta);}
    close(){
      const s=handle(this);
      if(!s.data)return;
      s.data=null;s.space=null;s.coded=null;s.visible=null;
    }
  }
  tag(VideoFrame,"VideoFrame");
  // Return unscaled, oriented RGBA. Canvas scaling uses the same sampler
  // as drawImage and never modifies the coded frame or its raw planes.
  canvas("videoReader",input=>{
    if(!states.has(input))return null;
    const {data,meta:m}=live(input);
    const crop=m.visible,turn=m.rotation%180!==0;
    const pixels=picture(data,m,crop,"RGBA","srgb",true);
    return [turn?crop.height:crop.width,turn?crop.width:crop.height,pixels,m.displayWidth,m.displayHeight];
  });
  function codec(action,kind,input,data){
    if(kind!=="VideoFrame")failed();
    if(action==="receive"){
      const init={...input,transfer:[data]};
      if(init.duration==null)delete init.duration;
      return new VideoFrame(data,init);
    }
    const s=states.get(input);
    if(!s?.data)failed();
    const m=s.meta;
    switch(action){
      case "validate":return true;
      case "clone":return create(s.data,m);
      case "close":s.data=null;s.space=null;s.coded=null;s.visible=null;return;
      case "pack":return [{format:m.format,codedWidth:m.codedWidth,codedHeight:m.codedHeight,
        visibleRect:m.visible,displayWidth:m.displayWidth,displayHeight:m.displayHeight,
        flip:m.flip,rotation:m.rotation,timestamp:m.timestamp,duration:m.duration,
        colorSpace:m.color,layout:m.source.rows.slice(0,formats[m.format].length).map(({offset,stride})=>({offset,stride}))},s.data];
      default:failed();
    }
  }
  return {VideoFrame,codec};
};
