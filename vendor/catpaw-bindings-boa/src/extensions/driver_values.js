// A Classic result has two parts. The encoded tree contains only primitive
// values and indices. Actual DOM wrappers travel separately and are checked
// again by the host before a reference is bound to the current document.
(function(tools) {
  "use strict";
  const {global, indirect, resolve, apply, then, encode, promise, array, create,
         proto, setProto, own, keys, tag, text, set, has, add, remove}=tools;
  const list=()=>setProto([],null);
  const pair=(type,data)=>{
    const p=list();p[0]=type;p[1]=data;return p;
  };
  const references=(root)=>{
    const nodes=list(), visiting=new set();
    let count=0;
    function clone(value,depth){
      if (++count>200000||depth>56)throw new Error("Command result exceeds the serialization budget");
      if (value===undefined||value===null)return null;
      const kind=typeof value;
      if (kind==="number"||kind==="string"||kind==="boolean")return value;
      if (kind==="bigint")return text(value);
      if (kind==="symbol")return null;
      if (value===global)return pair("window",0);
      if (kind==="object"){
        for(let i=0,n=global.length;i<n;i++){
          if(value===global[i])return pair("frame",i);
        }
      }
      if ((typeof global.Element==="function"&&apply(proto,global.Element.prototype,[value]))||
          (typeof global.ShadowRoot==="function"&&apply(proto,global.ShadowRoot.prototype,[value]))) {
        const index=nodes.length;
        nodes[index]=value;
        return pair("node",index);
      }
      if(apply(has,visiting,[value]))throw new TypeError("Cyclic object value");
      apply(add,visiting,[value]);
      try {
        if(own(value,"toJSON") && typeof value.toJSON==="function"){
          return clone(apply(value.toJSON,value,[]),depth+1);
        }
        const collection=array(value)||/^\[object (Arguments|NodeList|DOMTokenList|HTMLCollection|HTMLAllCollection|HTMLFormControlsCollection|HTMLOptionsCollection|FileList)\]$/.test(apply(tag,value,[]));
        if(collection){
          const result=list(), n=value.length;
          if(n>200000)throw new Error("Collection exceeds the serialization budget");
          for(let i=0;i<n;i++)result[i]=clone(value[i],depth+1);
          return pair("list",result);
        }
        const out=create(null), names=keys(value);
        for(let i=0;i<names.length;i++){
          const k=names[i];
          out[k]=clone(value[k],depth+1);
        }
        return pair("map",out);
      } finally {
        apply(remove,visiting,[value]);
      }
    }
    const packet=create(null);
    packet.data=encode(clone(root,0));
    packet.nodes=nodes;
    packet.size=nodes.length;
    return packet;
  };
  return (source,args,asynchronous)=>{
    // Arguments have already passed through the current frame's
    // reference table. Reconstruct child windows in this realm.
    const frameKey="frame-075b-4da1-b6ba-e579c2d3230a";
    function hydrate(v){
      if(!v||typeof v!=="object"||v===global)return v;
      if(typeof global.Node==="function"&&apply(proto,global.Node.prototype,[v]))return v;
      if(own(v,frameKey))return global[v[frameKey]];
      const names=keys(v);
      for(let i=0;i<names.length;i++){
        const name=names[i];
        v[name]=hydrate(v[name]);
      }
      return v;
    }
    hydrate(args);
    let fn;
    try{fn=indirect("(function(){\n"+source+"\n})")}
    catch(e){
      if(e.name!=="SyntaxError")throw e;
      fn=indirect("(async function(){\n"+source+"\n})");
    }
    const output=asynchronous?new promise((done,fail)=>{
      args[args.length]=done;
      const result=apply(fn,global,args);
      if(result!=null && typeof result.then==="function")apply(then,resolve(result),[done,fail]);
    }):apply(fn,global,args);
    return apply(then,resolve(output),[references]);
  };
})
