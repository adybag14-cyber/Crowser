// Executed once for each inspector realm. Object handles stay in this closure.
(() => {
  "use strict";
  const parse=JSON.parse, stringify=JSON.stringify, apply=Reflect.apply;
  const getDescriptor=Object.getOwnPropertyDescriptor;
  const objectPrototype=Object.prototype, arrayPrototype=Array.prototype;
  const thisWindow=globalThis;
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
  const isArray=Array.isArray, tag=Function.call.bind(Object.prototype.toString);
  const str=String, Big=BigInt, Num=Number, rex=RegExp, date=Date;
  const NativeMap=Map, NativeSet=Set, Weak=WeakRef;
  const handles=new NativeMap(), nodes=new NativeMap(), nodeIds=new WeakMap();
  const settle=Promise.resolve.bind(Promise), then=Promise.prototype.then;
  const entries=Map.prototype.entries, values=Set.prototype.values;
  const get=Function.call.bind(Map.prototype.get), set=Function.call.bind(Map.prototype.set);
  const hasKey=Function.call.bind(Map.prototype.has), remove=Function.call.bind(Map.prototype.delete);
  const map=Function.call.bind(Array.prototype.map), create=Object.create;
  const iso=Function.call.bind(Date.prototype.toISOString);
  const split=Function.call.bind(String.prototype.split);
  const nativeNode=typeof Node==="function"?Node:null;
  const nodeType=nativeNode && getDescriptor(nativeNode.prototype,"nodeType")?.get;
  // Attr is represented by a platform object and has a distinct native
  // nodeType accessor. Node.prototype's getter accepts only DOM tree IDs.
  const nativeAttr=typeof Attr==="function"?Attr:null;
  const attrType=nativeAttr && getDescriptor(nativeAttr.prototype,"nodeType")?.get;
  function isNode(value){
    if(!nativeNode || !(value instanceof nativeNode))return false;
    const getter=nativeAttr && value instanceof nativeAttr ? attrType : nodeType;
    try{return (getter?apply(getter,value,[]):value.nodeType)>0;}catch{return false;}
  }
  // Platform objects have no serializable properties unless BiDi defines
  // a more specific remote value. An inherited Node prototype alone does
  // not confer a node's internal slots.
  const getPrototypeOf=Object.getPrototypeOf, toStringTag=Symbol.toStringTag;
  function isPlatform(value,label){
    if(!label || label==="Object" || (nativeNode && value instanceof nativeNode))return false;
    const proto=getPrototypeOf(value);
    return proto && getDescriptor(proto,toStringTag)?.value===label &&
      getDescriptor(proto,"constructor")?.value?.name===label;
  }
  const nativeShadow=typeof ShadowRoot==="function"?ShadowRoot:null;
  const pending=[];
  let deep=false;
  const extract=Function.call.bind(Array.prototype.splice);
  const clearPending=()=>extract(pending,0);
  const signal=Symbol("BiDi conversion");
  const fail=(error,message)=>{throw {[signal]:true,error,message}};
  const invalid=what=>fail("invalid argument","Invalid "+what);
  const record=x=>typeof x==="object"&&x!==null&&!isArray(x);
  const has=Function.call.bind(Object.prototype.hasOwnProperty);
  let sequence=0, salt="";
  const idPrefix=context=>context+"-"+salt;
  function decode(x,messages,serialize,depth=0) {
    if (!record(x) || depth>128) invalid("local value");
    if (has(x,"sharedId")) {
      if (typeof x.sharedId!=="string") invalid("sharedId");
      const node=get(nodes,x.sharedId)?.deref();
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
        const items=map(v,inner);
        return x.type==="set"?new NativeSet(items):items;
      }
      case "object":case "map": {
        if(!isArray(v))invalid(x.type);
        const obj=x.type==="map"?new NativeMap():{};
        for(const pair of v) {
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
        if(!record(v)||typeof v.channel!=="string"||(has(v,"ownership")&&!["root","none"].includes(v.ownership)))invalid("channel");
        return data=>{
          if(messages.length>=1024)fail("unknown error","Channel queue is full");
          messages.push({channel:v.channel,data:serialize(data,v.serializationOptions||{},v.ownership==="root")});
        };
      default: invalid("local value type");
    }
  }

  function serialize(root,config,own,session) {
    const refs=new NativeMap(), objectLimit=config.maxObjectDepth??Infinity;
    const nodeLimit=config.maxDomDepth===null?Infinity:(config.maxDomDepth??0), shadows=config.includeShadowTree??"none";
    let visits=0;
    function visit(value,depth,domDepth) {
      if(++visits>200000||depth>160)fail("unknown error","Remote result exceeds serialization budget");
      if(depth>26) deep=true;
      let type=typeof value;
      if(value===null)return {type:"null"};
      if(type==="undefined")return {type};
      if(type==="boolean"||type==="string")return {type,value};
      if(type==="number")return {type,value:is(value,-0)?"-0":Num.isFinite(value)?value:str(value)};
      if(type==="bigint")return {type,value:str(value)};
      const known=get(refs,value);
      if(known) {
        known.internalId??=session+"-ref-"+(++sequence);
        const result={type:known.type,internalId:known.internalId};
        if(known.sharedId)result.sharedId=known.sharedId;
        return result;
      }
      let label="",windowContext;
      if(type==="object"){
        windowContext=contextOf(value,session);
        if(!windowContext)try{label=tag(value).slice(8,-1);}catch{}
        if(windowContext)type="window";
        else if(isNode(value))type="node";
        else if(isArray(value)) type="array";
        else if(label==="Set")type="set";
        else if(label==="Map")type="map";
        else if(label==="Date")type="date";
        else if(label==="RegExp")type="regexp";
        else if(label==="NodeList")type="nodelist";
        else if(label==="HTMLCollection")type="htmlcollection";
        else if(label==="ArrayBuffer"||label==="SharedArrayBuffer")type="arraybuffer";
        else if(typeof ArrayBuffer!=="undefined"&&ArrayBuffer.isView(value))type="typedarray";
        else if(["Error","DOMException"].includes(label))type="error";
        else if(label==="AsyncGenerator")type="generator";
        else if(["Promise","WeakMap","WeakSet","Generator","Proxy"].includes(label))type=label.toLowerCase();
      }
      const out={type};
      set(refs,value,out);
      const inner=item=>visit(item,depth+1,0);
      if(type==="node") {
        let nodeId=nodeIds.get(value);
        if(!nodeId) {
          nodeId=idPrefix(session)+"-node-"+(++sequence);
          nodeIds.set(value,nodeId);
          if(nodes.size>4096)for(const [id,ref] of nodes)if(!ref.deref())remove(nodes,id);
          set(nodes,nodeId,new Weak(value));
        }
        out.sharedId=nodeId;
        const data={nodeType:value.nodeType,childNodeCount:value.childNodes.length};
        if(value.nodeType===1) {
          data.localName=value.localName;
          data.namespaceURI=value.namespaceURI;
          data.attributes=create(null);
          for(const attr of value.attributes)data.attributes[attr.name]=attr.value;
          const shadow=value.shadowRoot;
          data.shadowRoot=shadow?visit(shadow,depth+1,domDepth):null;
        }
        if(value.nodeType===2) {
          data.localName=value.localName;
          data.namespaceURI=value.namespaceURI;
        }
        if(value.nodeValue!==null)data.nodeValue=value.nodeValue;
        const isShadow=nativeShadow&&value instanceof nativeShadow;
        if(isShadow)data.mode=value.mode;
        if(domDepth<nodeLimit && (!isShadow||shadows==="all"||(shadows==="open"&&value.mode==="open"))){
          data.children=[];
          for(const child of value.childNodes)data.children.push(visit(child,depth+1,domDepth+1));
        }
        out.value=data;
      }else if(type==="window")out.value={context:windowContext};
      else if(type==="regexp")out.value={pattern:value.source,flags:value.flags};
      else if(type==="date")out.value=iso(value);
      else if(depth<objectLimit) {
        switch(type){
          case "array":case "htmlcollection":case "nodelist": {
            const list=[];
            for(let i=0;i<value.length;i++)list.push(inner(value[i]));
            out.value=list; break;
          }
          case "set": {
            out.value=[];
            for(const item of apply(values,value,[]))out.value.push(inner(item));
            break;
          }
          case "map": {
            out.value=[];
            for(const pair of apply(entries,value,[])){
              const k=pair[0], v=pair[1];
              out.value.push([typeof k==="string"?k:inner(k),inner(v)]);
            }
            break;
          }
          case "object": {
            if(isPlatform(value,label))break;
            out.value=[];
            const names=keys(value);
            for(let i=0;i<names.length;i++){
              const key=names[i];
              out.value.push([key,inner(value[key])]);
            }
            break;
          }
        }
      }
      return out;
    }
    const value=visit(root,0,0);
    if(own&&root!==null&&["object","function","symbol"].includes(typeof root)) {
      const id=idPrefix(session)+"-handle-"+(++sequence);
      if(handles.size>=16384)fail("unsupported operation","Remote handle limit reached");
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
        if(typeof value!=="object"||value===null)return parts.push([0,value])-1;
        if(isArray(value))return parts.push([1,map(value,flatten)])-1;
        return parts.push([2,map(keys(value),key=>[key,flatten(value[key])])])-1;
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
      for(const line of split(stack,"\n")){
        const m=/^\s*at (.*?) \((.*):(\d+):(\d+)\)$/.exec(line);
        if(!m)continue;
        callFrames.push({functionName:m[1],url:m[2].replace(/^(?:unknown|eval) at /,"")||url,
          lineNumber:Math.max(0,+m[3]-1),columnNumber:Math.max(0,+m[4]-1)});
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
        for(const handle of options.handles)remove(handles,handle);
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
