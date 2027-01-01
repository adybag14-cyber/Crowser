// Executed once for each inspector realm. Object handles stay in this closure.
(() => {
  "use strict";
  const parse=JSON.parse, stringify=JSON.stringify, apply=Reflect.apply;
  const getDescriptor=Object.getOwnPropertyDescriptor;
  const objectPrototype=Object.prototype, arrayPrototype=Array.prototype;
  const thisWindow=globalThis;
  // The command prelude reads userActivation. Resolve its lazy window-event
  // bindings here, before page scripts can replace the installation intrinsics.
  void thisWindow.navigator?.userActivation;
  let parentWindow, topWindow;
  const contextOf=(v,own)=>{
    if(v===thisWindow)return own;
    // A promise can create, replace or remove children after dispatch.
    // Resolve live WindowProxy indices against the frame tree at completion.
    for(let i=0,n=thisWindow.length;i<n && i<65536;i++)if(v===thisWindow[i])return i+1;
    if(parentWindow && v===thisWindow.parent)return parentWindow;
    if(topWindow && v===thisWindow.top)return topWindow;
  };
  // Page-defined toJSON hooks must not observe the controller's result graph.
  // Copy only when a prototype supplies such a hook. Never edit page objects.
  function encode(value) {
    if(!getDescriptor(arrayPrototype,"toJSON") && !getDescriptor(objectPrototype,"toJSON"))
      return stringify(value);
    const clean=v=>{
      if(v===null||typeof v!=="object")return v;
      const result=isArray(v)?[]:create(null);
      if(isArray(v))define(result,"toJSON",{value:undefined});
      const props=keys(v);
      for(let i=0;i<props.length;i++){
        const key=props[i];
        define(result,key,{value:clean(v[key]),writable:true,enumerable:true,configurable:true});
      }
      return result;
    };
    return stringify(clean(value));
  }
  const keys=Object.keys, define=Object.defineProperty, is=Object.is;
  // Uncurry while the realm is pristine. Neither method lookup nor iteration
  // during conversion should dispatch through a page-modified prototype.
  const uncurry=fn=>Function.call.bind(fn);
  const getter=(ctor,key)=>uncurry(getDescriptor(ctor.prototype,key).get);
  const isArray=Array.isArray, tag=uncurry(objectPrototype.toString);
  const push=uncurry(arrayPrototype.push), includes=uncurry(arrayPrototype.includes);
  const slice=uncurry(String.prototype.slice), lower=uncurry(String.prototype.toLowerCase);
  const finite=Number.isFinite, isView=ArrayBuffer.isView;
  const str=String, Big=BigInt, Num=Number, rex=RegExp, date=Date;
  const NativeMap=Map, NativeSet=Set, Weak=WeakRef;
  const handles=new NativeMap(), nodes=new NativeMap(), nodeIds=new WeakMap();
  const settle=Promise.resolve.bind(Promise), then=Promise.prototype.then;
  const eachMap=uncurry(Map.prototype.forEach), eachSet=uncurry(Set.prototype.forEach);
  const size=getter(Map,"size"), add=uncurry(Set.prototype.add);
  const weakGet=uncurry(WeakMap.prototype.get), weakSet=uncurry(WeakMap.prototype.set);
  const deref=uncurry(Weak.prototype.deref);
  const get=uncurry(Map.prototype.get), set=uncurry(Map.prototype.set);
  const hasKey=uncurry(Map.prototype.has), remove=uncurry(Map.prototype.delete);
  const map=uncurry(Array.prototype.map), create=Object.create;
  const iso=uncurry(Date.prototype.toISOString);
  const split=uncurry(String.prototype.split), max=Math.max;
  const exec=uncurry(rex.prototype.exec), source=getter(rex,"source");
  // RegExp.prototype.flags itself performs overridable property reads.
  const flagGetters=map(["hasIndices","global","ignoreCase","multiline","dotAll","unicode","unicodeSets","sticky"],
    name=>getter(rex,name));
  const flags=value=>{
    let result="";
    for(let i=0;i<flagGetters.length;i++)if(flagGetters[i](value))result+="dgimsuvy"[i];
    return result;
  };
  const instanceOf=uncurry(Function.prototype[Symbol.hasInstance]);
  const nativeNode=typeof Node==="function"?Node:null;
  const nativeShadow=typeof ShadowRoot==="function"?ShadowRoot:null;
  // Attr lives outside the DOM arena and needs its own native accessors.
  const nativeAttr=typeof Attr==="function"?Attr:null;
  const dom=nativeNode && {
    nodeType:getter(Node,"nodeType"), nodeValue:getter(Node,"nodeValue"),
    childNodes:getter(Node,"childNodes"), nodeCount:getter(NodeList,"length"),
    localName:getter(Element,"localName"), namespaceURI:getter(Element,"namespaceURI"),
    attributes:getter(Element,"attributes"), attrCount:getter(NamedNodeMap,"length"),
    shadowRoot:getter(Element,"shadowRoot"), mode:getter(ShadowRoot,"mode"),
    elementCount:getter(HTMLCollection,"length")
  };
  const attr=nativeAttr && {
    nodeType:getter(Attr,"nodeType"), nodeValue:getter(Attr,"nodeValue"),
    localName:getter(Attr,"localName"), namespaceURI:getter(Attr,"namespaceURI"),
    name:getter(Attr,"name"), value:getter(Attr,"value")
  };
  function nodeType(value){
    if(!nativeNode || !instanceOf(nativeNode,value))return 0;
    try{return (nativeAttr && instanceOf(nativeAttr,value) ? attr : dom).nodeType(value);}
    catch{return 0;}
  }
  // Platform objects have no serializable properties unless BiDi defines
  // a more specific remote value. An inherited Node prototype alone does
  // not confer a node's internal slots.
  const getPrototypeOf=Object.getPrototypeOf, toStringTag=Symbol.toStringTag;
  function isPlatform(value,label){
    if(!label || label==="Object" || (nativeNode && instanceOf(nativeNode,value)))return false;
    const proto=getPrototypeOf(value);
    return proto && getDescriptor(proto,toStringTag)?.value===label &&
      getDescriptor(proto,"constructor")?.value?.name===label;
  }
  const pending=[];
  let deep=false;
  const extract=uncurry(Array.prototype.splice);
  const clearPending=()=>extract(pending,0);
  const signal=Symbol("BiDi conversion");
  const fail=(error,message)=>{throw {[signal]:true,error,message}};
  const invalid=what=>fail("invalid argument","Invalid "+what);
  const record=x=>typeof x==="object"&&x!==null&&!isArray(x);
  const has=uncurry(Object.prototype.hasOwnProperty);
  let sequence=0, salt="";
  const idPrefix=context=>context+"-"+salt;
  function decode(x,messages,serialize,depth=0) {
    if (!record(x) || depth>128) invalid("local value");
    if (has(x,"sharedId")) {
      if (typeof x.sharedId!=="string") invalid("sharedId");
      const ref=get(nodes,x.sharedId);
      const node=ref && deref(ref);
      if (!node) fail("no such node","No such node");
      return node;
    }
    if (has(x,"handle")) {
      if (typeof x.handle!=="string") invalid("handle");
      if (!hasKey(handles,x.handle)) fail("no such handle","Unknown remote handle");
      return get(handles,x.handle);
    }
    const v=x.value;
    const inner=item=>decode(item,messages,serialize,depth+1);
    switch(x.type) {
      case "undefined": return undefined;
      case "null": return null;
      case "boolean": case "string":
        if (typeof v!==x.type) invalid(x.type);
        return v;
      case "number":
        if (typeof v==="number")return v;
        if (v==="NaN"||v==="Infinity"||v==="-Infinity"||v==="-0")return Num(v);
        invalid("number");
        break;
      case "bigint":
        if(typeof v!=="string") invalid("bigint");
        try {return Big(v);} catch {invalid("bigint");}
        break;
      case "array":case "set": {
        if(!isArray(v)) invalid(x.type);
        if(x.type==="array")return map(v,inner);
        const items=new NativeSet();
        for(let i=0;i<v.length;i++)add(items,inner(v[i]));
        return items;
      }
      case "object":case "map": {
        if(!isArray(v))invalid(x.type);
        const obj=x.type==="map"?new NativeMap():{};
        for(let i=0;i<v.length;i++) {
          const pair=v[i];
          if(!isArray(pair)||pair.length!==2) invalid("mapping");
          const key=typeof pair[0]==="string"?pair[0]:inner(pair[0]);
          const value=inner(pair[1]);
          if(x.type==="map")set(obj,key,value);
          else define(obj,key,{value,writable:true,enumerable:true,configurable:true});
        }
        return obj;
      }
      case "date": {
        if(typeof v!=="string")invalid("date");
        // Rust validates the string format before dispatch. TimeClip
        // can still yield an Invalid Date for a well-formed value.
        return new date(v);
      }
      case "regexp":
        if(!record(v)||typeof v.pattern!=="string"||(has(v,"flags")&&typeof v.flags!=="string"))invalid("regexp");
        try{return new rex(v.pattern,v.flags);}catch{invalid("regexp");}
        break;
      case "channel":
        if(!record(v)||typeof v.channel!=="string"||(has(v,"ownership")&&!includes(["root","none"],v.ownership)))invalid("channel");
        return data=>{
          if(messages.length>=1024)fail("unknown error","Channel queue is full");
          push(messages,{channel:v.channel,data:serialize(data,v.serializationOptions||{},v.ownership==="root")});
        };
      default: invalid("local value type");
    }
  }

  // HTMLAllCollection has legacy typeof "undefined" but is a platform object.
  const typeOf=v=>typeof v==="undefined" && v!==undefined?"object":typeof v;
  function serialize(root,config,own,session) {
    const refs=new NativeMap(), objectLimit=config.maxObjectDepth??Infinity;
    const nodeLimit=config.maxDomDepth===null?Infinity:(config.maxDomDepth??0), shadows=config.includeShadowTree??"none";
    let visits=0;
    function visit(value,depth,domDepth) {
      if(++visits>200000||depth>160)fail("unknown error","Remote result exceeds serialization budget");
      if(depth>26) deep=true;
      let type=typeOf(value);
      if(value===null)return {type:"null"};
      if(type==="undefined")return {type};
      if(type==="boolean"||type==="string")return {type,value};
      if(type==="number")return {type,value:is(value,-0)?"-0":finite(value)?value:str(value)};
      if(type==="bigint")return {type,value:str(value)};
      const known=get(refs,value);
      if(known) {
        known.internalId??=session+"-ref-"+(++sequence);
        const result={__proto__:null,type:known.type,internalId:known.internalId};
        // A WindowProxy always carries its browsing context, including
        // repeated references inside maps and other containers.
        if(known.type==="window")result.value=known.value;
        if(known.sharedId)result.sharedId=known.sharedId;
        return result;
      }
      let label="",windowContext,kind;
      if(type==="object"){
        windowContext=contextOf(value,session);
        if(!windowContext)kind=nodeType(value);
        if(!windowContext && !kind)try{label=slice(tag(value),8,-1);}catch{}
        if(windowContext)type="window";
        else if(kind)type="node";
        else if(isArray(value)) type="array";
        else if(label==="Set")type="set";
        else if(label==="Map")type="map";
        else if(label==="Date")type="date";
        else if(label==="RegExp")type="regexp";
        else if(label==="NodeList")type="nodelist";
        else if(label==="HTMLCollection")type="htmlcollection";
        else if(label==="ArrayBuffer"||label==="SharedArrayBuffer")type="arraybuffer";
        else if(isView(value))type="typedarray";
        else if(includes(["Error","DOMException"],label))type="error";
        else if(label==="AsyncGenerator")type="generator";
        else if(includes(["Promise","WeakMap","WeakSet","Generator","Proxy"],label))type=lower(label);
      }
      const out={__proto__:null,type};
      set(refs,value,out);
      const inner=item=>visit(item,depth+1,0);
      if(type==="node") {
        let nodeId=weakGet(nodeIds,value);
        if(!nodeId) {
          nodeId=idPrefix(session)+"-node-"+(++sequence);
          weakSet(nodeIds,value,nodeId);
          if(size(nodes)>4096)eachMap(nodes,(ref,id)=>{if(!deref(ref))remove(nodes,id);});
          set(nodes,nodeId,new Weak(value));
        }
        out.sharedId=nodeId;
        const children=dom.childNodes(value);
        const data={__proto__:null,nodeType:kind,childNodeCount:dom.nodeCount(children)};
        const access=kind===2?attr:dom;
        if(kind===1 || kind===2){
          data.localName=access.localName(value);
          data.namespaceURI=access.namespaceURI(value);
        }
        if(kind===1){
          data.attributes=create(null);
          const attrs=dom.attributes(value);
          for(let i=0,n=dom.attrCount(attrs);i<n;i++){
            const item=attrs[i];
            data.attributes[attr.name(item)]=attr.value(item);
          }
          const shadow=dom.shadowRoot(value);
          data.shadowRoot=shadow?visit(shadow,depth+1,domDepth):null;
        }
        const text=access.nodeValue(value);
        if(text!==null)data.nodeValue=text;
        const isShadow=nativeShadow&&instanceOf(nativeShadow,value);
        if(isShadow)data.mode=dom.mode(value);
        if(domDepth<nodeLimit && (!isShadow||shadows==="all"||(shadows==="open"&&data.mode==="open"))){
          data.children=[];
          for(let i=0;i<data.childNodeCount;i++)push(data.children,visit(children[i],depth+1,domDepth+1));
        }
        out.value=data;
      }else if(type==="window")out.value={context:windowContext};
      else if(type==="regexp")out.value={pattern:source(value),flags:flags(value)};
      else if(type==="date")out.value=iso(value);
      else if(depth<objectLimit) {
        switch(type){
          case "array":case "htmlcollection":case "nodelist": {
            const list=[];
            const n=type==="array"?value.length:type==="nodelist"?dom.nodeCount(value):dom.elementCount(value);
            for(let i=0;i<n;i++)push(list,inner(value[i]));
            out.value=list; break;
          }
          case "set": {
            out.value=[];
            eachSet(value,item=>push(out.value,inner(item)));
            break;
          }
          case "map": {
            out.value=[];
            eachMap(value,(v,k)=>push(out.value,[typeof k==="string"?k:inner(k),inner(v)]));
            break;
          }
          case "object": {
            if(isPlatform(value,label))break;
            out.value=[];
            const names=keys(value);
            for(let i=0;i<names.length;i++){
              const key=names[i];
              push(out.value,[key,inner(value[key])]);
            }
            break;
          }
        }
      }
      return out;
    }
    const value=visit(root,0,0);
    if(own&&root!==null&&includes(["object","function","symbol"],typeOf(root))) {
      const id=idPrefix(session)+"-handle-"+(++sequence);
      if(size(handles)>=16384)fail("unsupported operation","Remote handle limit reached");
      set(handles,id,root);
      value.handle=id;
    }
    return value;
  }

  return (value, thrown, url, id, encoded) => {
    const options=parse(encoded), messages=pending, realm=options.realm;
    deep=false;
    parentWindow=options.parentWindow;
    topWindow=options.topWindow;
    if(!salt)salt=id;
    const stringify=(v,cfg,own)=>serialize(v,cfg,own,options.context);
    const complete=out=>{
      if(options.preload)return "{}";
      const result={out,messages:clearPending()};
      if(!deep)return encode(result);
      // Pass deeply nested values over the internal JSON bridge as a
      // postorder list. This keeps the JSON decoder's recursion guard on.
      const parts=[];
      const flatten=value=>{
        if(typeof value!=="object"||value===null)return push(parts,[0,value])-1;
        if(isArray(value))return push(parts,[1,map(value,flatten)])-1;
        return push(parts,[2,map(keys(value),key=>[key,flatten(value[key])])])-1;
      };
      flatten(result);
      return encode({parts});
    };
    const error=e=>{
      if(e&&e[signal])return encode({failure:{error:e.error,message:e.message},messages:[]});
      let text="Exception",exception={type:"error"};
      try{text=str(e);}catch{}
      try{exception=stringify(e,options.serializationOptions,options.resultOwnership==="root");}catch{}
      const callFrames=[];
      let stack="";
      try{stack=str(e?.stack||"");}catch{}
      const lines=split(stack,"\n");
      for(let i=0;i<lines.length;i++){
        const m=exec(/^\s*at (.*?) \((?:(?:unknown|eval) at )?(.*):(\d+):(\d+)\)$/,lines[i]);
        if(!m)continue;
        push(callFrames,{functionName:m[1],url:m[2]||url,
          lineNumber:max(0,+m[3]-1),columnNumber:max(0,+m[4]-1)});
      }
      return complete({realm,type:"exception",exceptionDetails:{text,exception,
        lineNumber:callFrames[0]?.lineNumber||0,columnNumber:callFrames[0]?.columnNumber||0,stackTrace:{callFrames}}});
    };
    const success=v=>{
      try{return complete({realm,type:"success",result:stringify(v,options.serializationOptions,options.resultOwnership==="root")});}
      catch(e){return error(e);}
    };
    try{
      if(options.action==="script.disown"){
        for(let i=0;i<options.handles.length;i++)remove(handles,options.handles[i]);
        return complete({});
      }
      if(thrown)return error(value);
      if(options.action==="script.callFunction") {
        const args=map(options.arguments,arg=>decode(arg,messages,stringify));
        const receiver=has(options,"this")?decode(options.this,messages,stringify):undefined;
        value=apply(value,receiver,args);
      }
      return options.awaitPromise?apply(then,settle(value),[success,error]):success(value);
    }catch(e){return error(e);}
  };
})()
