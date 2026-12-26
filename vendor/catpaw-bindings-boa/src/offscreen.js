// Image sources and transfers use detached canvases in the requesting realm.
// Pixel allocation and decoding happen in Rust. No document is required in a worker.
(function(allocate, clearPixels) {
  "use strict";
  const backing = new WeakMap(), converted = new WeakSet(), transferred = new WeakSet();
  const renderers = new WeakMap(), contexts = new WeakSet(), frames = new WeakMap();
  const nativeContext = globalThis.HTMLCanvasElement?.prototype.getContext;
  const key = {};
  const invalid = message => new DOMException(message, "InvalidStateError");
  function dimension(value) {
    const x = Math.trunc(+value);
    if (!Number.isFinite(x) || x<0 || x>4294967295) throw new TypeError("Invalid canvas dimension");
    return x;
  }
  function checkedSize(w,h) {
    if (w>32768 || h>32768 || w*h>16777216) throw new RangeError("Bitmap too large");
  }
  function make(w,h) {
    checkedSize(w,h);
    const c=allocate();
    c.width=w;
    c.height=h;
    return c;
  }
  function element(obj) {
    const c=backing.get(obj);
    if(!c) throw new TypeError("Illegal invocation");
    return c;
  }
  function source(value) {
    if(value instanceof ImageBitmap) {
      const canvas=frames.get(value);
      if(!canvas) throw invalid("Closed image bitmap");
      return canvas;
    }
    return backing.get(value) ?? value;
  }
  function context(c) {
    return nativeContext ? nativeContext.call(c, "2d") : c.getContext("2d");
  }
  function snapshot(value, rect, options) {
    const c=source(value);
    const width=c.naturalWidth??c.width, height=c.naturalHeight??c.height;
    if(!width || !height) throw invalid("Empty image");
    let [x,y,sw,sh] = rect || [0,0,width,height];
    if(!sw||!sh) throw new RangeError("Empty crop");
    if(sw<0){x+=sw;sw=-sw;}
    if(sh<0){y+=sh;sh=-sh;}
    const w=options.resizeWidth===undefined?undefined:dimension(options.resizeWidth);
    const h=options.resizeHeight===undefined?undefined:dimension(options.resizeHeight);
    if(w===0||h===0) throw new RangeError("Empty resize");
    const outW=w??(h===undefined?sw:Math.ceil(h*sw/sh)), outH=h??Math.ceil(outW*sh/sw);
    const target=make(outW,outH), ctx=context(target);
    if(options.imageOrientation==="flipY"){ctx.translate(0,outH);ctx.scale(1,-1);}
    ctx.imageSmoothingEnabled=options.resizeQuality!=="pixelated";
    ctx.drawImage(c,x,y,sw,sh,0,0,outW,outH);
    return new ImageBitmap(key,target);
  }
  class ImageBitmap {
    constructor(secret,canvas) {
      if(secret!==key) throw new TypeError("Illegal constructor");
      frames.set(this,canvas);
    }
    get width(){return frames.get(this)?.width??0;}
    get height(){return frames.get(this)?.height??0;}
    close(){
      const canvas=frames.get(this);
      if(canvas) {
        frames.delete(this);
        canvas.width=0;
        canvas.height=0;
      }
    }
    get [Symbol.toStringTag]() {return "ImageBitmap";}
  }
  async function createImageBitmap(input,...args) {
    if(input==null) throw new TypeError("Image source required");
    if(args.length===2||args.length===3) throw new TypeError("Invalid crop arguments");
    const crop=args.length>=4 ? args.splice(0,4).map(x=>x|0) : null;
    const options=args[0]??{};
    if(crop && (!crop[2] || !crop[3])) throw new RangeError("Empty crop");
    let src=input;
    if(input instanceof Blob) {
      src=allocate(input);
    } else if(input instanceof ImageData) {
      src=make(input.width,input.height);
      context(src).putImageData(input,0,0);
    } else if(!(frames.has(input)||backing.has(input)||input instanceof ImageBitmap ||
               (globalThis.HTMLCanvasElement && input instanceof HTMLCanvasElement) ||
               (globalThis.HTMLImageElement && input instanceof HTMLImageElement))) {
      throw new TypeError("Unsupported image source");
    }
    return snapshot(src,crop,options);
  }
  class ImageBitmapRenderingContext {
    constructor(secret,owner,canvas){
      if(secret!==key) throw new TypeError("Illegal constructor");
      Object.defineProperty(this,"canvas",{value:owner});
      backing.set(this,canvas);
    }
    transferFromImageBitmap(bitmap){
      const canvas=element(this);
      if(bitmap==null){clearPixels(canvas);return;}
      if(!(bitmap instanceof ImageBitmap)) throw new TypeError("Expected an ImageBitmap");
      const src=source(bitmap);
      canvas.width=src.width;
      canvas.height=src.height;
      context(canvas).drawImage(src,0,0);
      bitmap.close();
    }
    get [Symbol.toStringTag]() {return "ImageBitmapRenderingContext";}
  }
  function renderer(owner,canvas) {
    if(contexts.has(canvas)) return null;
    if(!renderers.has(canvas))renderers.set(canvas,new ImageBitmapRenderingContext(key,owner,canvas));
    return renderers.get(canvas);
  }
  class OffscreenCanvas extends EventTarget {
    constructor(width,height){
      super();
      backing.set(this,make(dimension(width),dimension(height)));
    }
    get width(){return element(this).width;}
    get height(){return element(this).height;}
    set width(w){const c=element(this);w=dimension(w);checkedSize(w,c.height);c.width=w;}
    set height(h){const c=element(this);h=dimension(h);checkedSize(c.width,h);c.height=h;}
    getContext(kind,options){
      if(arguments.length===0) throw new TypeError("A context type is required");
      const c=element(this);
      kind = `${kind}`;
      if (!["2d","bitmaprenderer","webgl","webgl2","webgpu"].includes(kind))
        throw new TypeError("Invalid offscreen rendering context");
      if(kind==="bitmaprenderer")return renderer(this,c);
      if(renderers.has(c))return null;
      if(kind!=="2d")return null;
      const ctx=nativeContext?nativeContext.call(c,"2d",options):c.getContext("2d",options);
      if(!ctx||converted.has(ctx))return ctx;
      contexts.add(c);
      Object.defineProperty(ctx,"canvas",{configurable:true,value:this});
      converted.add(ctx);
      return ctx;
    }
    transferToImageBitmap() {
      const c=element(this);
      if(!contexts.has(c)&&!renderers.has(c)) throw invalid("A context must be created first");
      const bmp=snapshot(c,null,{});
      clearPixels(c);
      return bmp;
    }
    convertToBlob(options={}){
      const c=element(this);
      return new Promise((resolve,reject)=>{
        if(!c.width||!c.height)return reject(new DOMException("Empty bitmap","IndexSizeError"));
        c.toBlob(blob=>blob?resolve(blob):reject(new DOMException("Encoding failed","EncodingError")),
                 options?.type??"image/png",options?.quality);
      });
    }
    get [Symbol.toStringTag](){return "OffscreenCanvas";}
  }
  const proto=globalThis.CanvasRenderingContext2D.prototype;
  for (const method of ["drawImage","createPattern"]) {
    const original=proto[method];
    if(original)proto[method]=function(value,...args){return original.call(this,source(value),...args);};
  }
  if(globalThis.HTMLCanvasElement) {
    const el=HTMLCanvasElement.prototype;
    Object.defineProperty(el,"transferControlToOffscreen",{
      configurable:true,writable:true,value:function(){
        if(transferred.has(this)||contexts.has(this)||renderers.has(this))throw invalid("Already in use");
        const canvas=new OffscreenCanvas(0,0);
        backing.set(canvas,this);
        transferred.add(this);
        return canvas;
      }
    });
    el.getContext=function(type,...options) {
      if(!arguments.length) throw new TypeError("A context type is required");
      if(transferred.has(this))throw invalid("Canvas was transferred");
      if(type==="bitmaprenderer")return renderer(this,this);
      if(renderers.has(this))return null;
      const ctx=nativeContext.call(this,type,...options);
      if(ctx)contexts.add(this);
      return ctx;
    };
  }
  return {OffscreenCanvas, ImageBitmap, createImageBitmap, ImageBitmapRenderingContext};
})
