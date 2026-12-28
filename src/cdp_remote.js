// Describe values in their owning realm. Property inspection uses descriptors
// so that asking for a getter does not call the getter.
(() => {
  // Capture native promise and JSON operations before evaluating page code.
  const Promise=globalThis.Promise, resolve=Promise.resolve.bind(Promise);
  const JSON={parse:globalThis.JSON.parse, stringify:globalThis.JSON.stringify};
  const map=Function.call.bind(Array.prototype.map);
  const describe=(url, id, options, completion, thrown) => {
  const objects = globalThis.__crowserObjects ??= Object.create(null);
  const groups = globalThis.__crowserObjectGroups ??= Object.create(null);
  const group = options.objectGroup;
  let serial = 0;

  function wrap(value, byValue = false, key = id) {
    const type = typeof value;
    if (type === "undefined") return {type};
    if (value === null) return {type, subtype:"null", value:null, description:"null"};
    if (type === "bigint" || (type === "number" && (!Number.isFinite(value) || Object.is(value, -0)))) {
      const data = type === "bigint" ? String(value) + "n" : Object.is(value,-0) ? "-0" : String(value);
      return {type, unserializableValue:data, description:data};
    }
    if (type !== "object" && type !== "function" && type !== "symbol") return {type, value};
    if (byValue) {
      if (type !== "object") return {type};
      try {
        // This is a final by-value result. Preserve root toJSON semantics
        // and never parse and stringify the same graph a second time.
        const encoded = JSON.stringify(value);
        return encoded === undefined ? {type} : '{"type":"object","value":' + encoded + '}';
      } catch (e) {
        if (e instanceof TypeError && /cyclic|circular|recursive|cycle/i.test(e.message))
          return {serializationError:"Object reference chain is too long"};
        throw e;
      }
    }
    objects[key] = value;
    if (group) (groups[group] ??= new Set()).add(key);
    const proto = Object.getPrototypeOf(value);
    const ctor = proto && Object.getOwnPropertyDescriptor(proto, "constructor")?.value;
    const className = type === "symbol" ? undefined : ctor?.name || "Object";
    const subtype = Array.isArray(value) ? "array" : typeof Node !== "undefined" && value instanceof Node ? "node" :
        value instanceof Promise ? "promise" : value instanceof Map ? "map" :
        value instanceof Set ? "set" : value instanceof RegExp ? "regexp" :
        value instanceof Error ? "error" : value instanceof Date ? "date" :
        value instanceof ArrayBuffer ? "arraybuffer" : value instanceof DataView ? "dataview" :
        ArrayBuffer.isView(value) ? "typedarray" : undefined;
    const description = type === "symbol" ? String(value) : type === "function" ? Function.prototype.toString.call(value) :
        subtype === "array" ? "Array(" + value.length + ")" : subtype === "error" ? String(value) : className;
    const object={type, subtype, objectId:key, className, description};
    if (options.console && type==="object") {
      // Preview own data properties without evaluating accessors.
      const properties=[];
      let overflow=false;
      for(const name of Object.getOwnPropertyNames(value)) {
        const d=Object.getOwnPropertyDescriptor(value,name);
        if (!d?.enumerable) continue;
        if (properties.length>=5) {overflow=true;break;}
        if (!("value" in d)) {properties.push({name,type:"accessor"});continue;}
        const v=d.value, type=typeof v;
        const text=v===null?"null":type==="object"?(Array.isArray(v)?"Array":"Object"):
          type==="function"?"function":String(v).slice(0,180);
        properties.push({name,type,value:text,...(v===null?{subtype:"null"}:{})});
      }
      object.preview={type,subtype,description,overflow,properties};
    }
    return object;
  }
  function reference(v) {
    return wrap(v, false, id + ":" + ++serial);
  }
  function inspect() {
    if (!Object.hasOwn(objects, options.objectId)) return {missing:true};
    const original = objects[options.objectId];
    const result = [], seen = new Set(), chain = new Set();
    let obj = original;
    while (obj && !chain.has(obj) && result.length < 2048) {
      chain.add(obj);
      for (const k of Reflect.ownKeys(obj)) {
        if (seen.has(k)) continue;
        seen.add(k);
        if (options.nonIndexedPropertiesOnly && typeof k === "string" && /^(0|[1-9]\d*)$/.test(k)) continue;
        const d = Object.getOwnPropertyDescriptor(obj,k);
        if (!d || (options.accessorPropertiesOnly && "value" in d)) continue;
        const item = {name:String(k), isOwn:obj===original, enumerable:d.enumerable, configurable:d.configurable};
        if (typeof k === "symbol") item.symbol=reference(k);
        if ("value" in d) {
          item.value=reference(d.value);
          item.writable=d.writable;
        } else {
          if (d.get) item.get=reference(d.get);
          if (d.set) item.set=reference(d.set);
        }
        result.push(item);
        if (result.length===2048) break;
      }
      if (options.ownProperties) break;
      obj=Object.getPrototypeOf(obj);
    }
    const proto=Object.getPrototypeOf(original);
    const internalProperties=proto && !options.accessorPropertiesOnly ?
        [{name:"[[Prototype]]",value:reference(proto)}] : [];
    return {result,internalProperties};
  }
  if (options.inspect) return inspect();
  if (options.console && !thrown) return map(completion,reference);

  function exception(error) {
    const description = String(error);
    const stack = typeof error?.stack === "string" ? error.stack : "";
    const frames = [];
    for (const line of stack.split("\n")) {
      const location = line.match(/^\s*at (.*?) \((.*?):(\d+):(\d+)\)$/);
      if (!location) continue;
      const name=location[1];
      const origin=location[2].replace(/^(?:unknown|eval) at /,"");
      frames.push({functionName:name.startsWith("<")?"":name,scriptId:"",url:origin||url,
        lineNumber:Math.max(0, Number(location[3])-1),columnNumber:Math.max(0,Number(location[4])-1)});
      if (name === "<eval>" || name === "<main>") break;
    }
    const object=wrap(error);
    object.description=description+(stack?"\n"+stack:"");
    return {thrown:{text:"Uncaught",exception:object,stackTrace:{callFrames:frames},
      lineNumber:frames[0]?.lineNumber||0,columnNumber:frames[0]?.columnNumber||0,url:frames[0]?.url||url}};
  }
  try {
    if (thrown) return exception(completion);
    const value = completion;
    if (!options.wait) return wrap(value, options.byValue);
    return resolve(value).then(v=>wrap(v, options.byValue),exception);
  } catch(error) {
    return exception(error);
  }
  };
  const serialize = result => typeof result === "string" ? result : JSON.stringify(result);
  return (value,thrown,url,id,encoded)=>{
    const options=JSON.parse(encoded);
    const result=describe(url,id,options,value,thrown);
    if (options.wait && result instanceof Promise) return result.then(serialize);
    return serialize(result);
  };
})()
