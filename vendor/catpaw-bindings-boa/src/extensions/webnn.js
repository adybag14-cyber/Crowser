((execute,compileDictionary,extend) => {
  "use strict";
  // A context has no GPU dependency. Descriptors are validated before
  // allocating data. A compiled graph retains only its reachable inputs.
  const MAX_BYTES = 64 * 1024 * 1024, RANK = 8;
  const typed = {float32:Float32Array, float16:Float16Array, int32:Int32Array,
    uint32:Uint32Array, int8:Int8Array, uint8:Uint8Array, int64:BigInt64Array, uint64:BigUint64Array};
  const all = Object.keys(typed), floats = ["float32","float16"];
  const numeric = [...floats,"int32"];
  const logical = ["uint8"];
  const contexts = new WeakMap(), tensors = new WeakMap(), builders = new WeakMap(),
        operands = new WeakMap(), graphs = new WeakMap(), operators = new Map();
  const define = Object.defineProperty;
  const bytes = value => new Uint8Array(value);
  const info = d => ({dataType:d.dataType,shape:d.shape});
  const own = (obj,key) => Object.prototype.hasOwnProperty.call(obj,key);
  const illegal = () => { throw new TypeError("Illegal constructor"); };
  const invalid = msg => { throw new DOMException(msg, "InvalidStateError"); };
  const unsupported = msg => { throw new DOMException(msg, "NotSupportedError"); };
  function fail(message,options) {
    const label = options?.label;
    throw new TypeError((label == null || label === "" ? "" : "["+String(label)+"] ") + message);
  }
  function slot(map,object) {
    const state = map.get(object);
    if (!state) fail("Incompatible receiver");
    return state;
  }
  function create(Type,map,state) {
    const value = Object.create(Type.prototype);
    map.set(value,state);
    return value;
  }
  function count(v,options) {
    const n = Math.trunc(+v);
    if (!(n >= 0 && n <= 4294967295)) fail("Expected an unsigned integer",options);
    return n;
  }
  function sequence(source,options) {
    if (source == null || typeof source === "string" || typeof source[Symbol.iterator] !== "function")
      fail("Expected a sequence of dimensions",options);
    const a = [];
    for (const v of source) {
      if (a.length >= RANK) fail("The tensor rank is too large",options);
      a.push(count(v,options));
    }
    return a;
  }
  function descriptor(dataType,shape,options) {
    if (!own(typed,dataType)) fail("Unsupported operand data type",options);
    const dims = sequence(shape,options);
    let size = 1;
    for (const d of dims) {
      if (!d) fail("Tensor dimensions must be positive",options);
      size *= d;
    }
    const length = size * typed[dataType].BYTES_PER_ELEMENT;
    if (length > MAX_BYTES) fail("Maximum tensor byte length exceeded",options);
    return {dataType, shape:Object.freeze(dims), length};
  }
  function describe(desc) {
    if (!desc || typeof desc !== "object") fail("Expected a tensor descriptor");
    return descriptor(String(desc.dataType),desc.shape);
  }
  const sameShape = (a,b) => a.length === b.length && a.every((n,i)=>n===b[i]);
  function view(source) {
    try {
      if (ArrayBuffer.isView(source)) return new Uint8Array(source.buffer,source.byteOffset,source.byteLength);
      if (source instanceof ArrayBuffer || (typeof SharedArrayBuffer === "function" && source instanceof SharedArrayBuffer))
        return bytes(source);
    } catch (_) {}
    fail("Expected an attached buffer source");
  }
  function takeData(desc,source) {
    const raw = view(source);
    if (raw.byteLength !== desc.length) fail("Buffer length does not match tensor descriptor");
    return raw.slice();
  }
  function contextOf(obj) {
    const c = slot(contexts,obj);
    if (c.dead) invalid("The MLContext has been destroyed");
    return c;
  }
  function active(builder) {
    const b = slot(builders,builder);
    if (b.built || b.context.dead) invalid("This builder is no longer active");
    return b;
  }
  function tensor(c,obj) {
    const t = slot(tensors,obj);
    if (t.context !== c) fail("Tensor belongs to another context");
    if (!t.data) invalid("The tensor has been destroyed");
    return t;
  }
  function newTensor(c,d,source,readable,writable,constant) {
    // Count only still-reachable tensor storage. Weak handles avoid
    // forcing a context to own every resource created during its life.
    if (c.allocated + d.length > 256 * 1024 * 1024) {
      let live=0;
      c.owned=c.owned.filter(ref=>{
        const data=ref.deref()?.data;
        if(!data)return false;
        live+=data.byteLength;
        return true;
      });
      c.allocated=live;
      if(live+d.length>256*1024*1024)
        throw new DOMException("The context's tensor budget is exhausted","QuotaExceededError");
    }
    const data = constant ? takeData(d,source) : new Uint8Array(d.length);
    c.allocated+=d.length;
    const value = {context:c,...d,data,readable,writable,constant};
    if ((c.owned.length & 127) === 127) c.owned = c.owned.filter(r=>r.deref()?.data);
    c.owned.push(new WeakRef(value));
    return create(MLTensor,tensors,value);
  }
  function operand(b,d,node) { return create(MLOperand,operands,{builder:b,...d,...node}); }
  function sourceOf(b,value,options) {
    const d = operands.get(value);
    if (!d || d.builder !== b) fail("Expected an operand from the same builder",options);
    return d;
  }
  function numericValue(type,value,options) {
    if (!all.includes(type)) fail("Unknown scalar type",options);
    const big = type === "int64" || type === "uint64";
    if (typeof value !== "bigint" && typeof value !== "number") fail("Expected a numeric value",options);
    if(typeof value==="bigint"&&!big)fail("BigInt requires a 64-bit integer type",options);
    if(floats.includes(type))return new typed[type]([value])[0];
    const limits = {int8:[-128,127],uint8:[0,255],int32:[-2147483648,2147483647],
      uint32:[0,4294967295],int64:[-(1n<<63n),(1n<<63n)-1n],uint64:[0n,(1n<<64n)-1n]}[type];
    if(Number.isNaN(value))value=0;
    if(value<=limits[0])return limits[0];
    if(value>=limits[1])return limits[1];
    const integer=typeof value==="number"?Math.trunc(value):value;
    return big?BigInt(integer):integer;
  }
  // JSON has no representation for non-finite floats or negative zero.
  function encodedNumber(n){
    if(Object.is(n,-0))return "-0";
    return n===undefined||Number.isFinite(n)?n:String(n);
  }
  function asRecord(obj) {
    if (!obj || typeof obj !== "object") fail("Expected a record");
    return Object.entries(obj);
  }
  function describeBindings(c,expected,provided,writing) {
    const result = new Map();
    for (const [name,item] of asRecord(provided)) {
      const required = expected.get(name);
      const actual = tensor(c,item);
      if (!required || actual.dataType !== required.dataType || !sameShape(actual.shape,required.shape))
        fail("Tensor descriptor mismatch for "+name);
      if (writing && actual.constant) fail("A graph output cannot be constant");
      result.set(name,actual);
    }
    if (result.size !== expected.size) fail("Missing named tensor");
    return result;
  }
  function compile(b,outputRecord) {
    const outputs = new Map(), inputs = new Map(), sequence = [];
    for (const [name,value] of asRecord(outputRecord)) {
      const record=sourceOf(b,value);
      if (!name || !record.op) fail("The graph must return named operator results");
      outputs.set(name,record);
    }
    if (!outputs.size) fail("At least one named result is required");
    const seen = new Set(), uses = new Map();
    for (const node of outputs.values()) {
      uses.set(node,(uses.get(node)||0)+1);
      const stack = [[node,false]];
      while (stack.length) {
        const [item,ready]=stack.pop();
        if (seen.has(item)) continue;
        if (!ready && item.op) {
          stack.push([item,true]);
          for (const input of item.inputs) {
            uses.set(input,(uses.get(input)||0)+1);
            stack.push([input,false]);
          }
        } else {
          if (item.name !== undefined) {
            if (inputs.has(item.name) && inputs.get(item.name)!==item) fail("Duplicate graph input name");
            inputs.set(item.name,item);
          }
          // Descriptor inference for a transposed convolution uses the
          // filter output channels per group. This CPU kernel additionally
          // requires a whole number of input channels in every partition.
          if(item.op==="convTranspose2d"){
            const {groups,layout}=JSON.parse(item.program).options;
            if(item.inputs[0].shape[layout.indexOf("c")]%groups)
              unsupported("Uneven input channel groups on this CPU backend");
          }
          seen.add(item);
          sequence.push(item);
        }
      }
    }
    return {context:b.context,outputs,inputs,sequence,uses,dead:false};
  }
  function dispatchGraph(c,g,inputs,outputs) {
    if(g.context!==c)fail("Graph belongs to another context");
    if(g.dead)invalid("The graph has been destroyed");
    const supplied=describeBindings(c,g.inputs,inputs,false);
    const results=describeBindings(c,g.outputs,outputs,true);
    const taken=new Set(supplied.values());
    for (const t of results.values()) {
      if (taken.has(t)) fail("A tensor cannot be written more than once or used as input and output");
      taken.add(t);
    }
    const store=new Map(), uses=new Map(g.uses);
    let live=0;
    for (const node of g.sequence) {
      if (node.name!==undefined) store.set(node,supplied.get(node.name).data);
      else if (node.constant) store.set(node,node.constant);
      else {
        if (live+node.length>256*1024*1024) unsupported("Graph exceeds the CPU workspace limit");
        const target=new Uint8Array(node.length);
        execute(node.program,target.buffer,...node.inputs.map(a=>store.get(a).buffer));
        store.set(node,target);
        live+=node.length;
        for (const input of node.inputs) {
          const count=uses.get(input)-1;
          if (count===0) {
            if(input.op) live-=input.length;
            store.delete(input);
          }
          uses.set(input,count);
        }
      }
    }
    for(const [name,node] of g.outputs) results.get(name).data.set(store.get(node));
  }
  class ML {
    constructor() { illegal(); }
    async createContext(options={}) {
      if (this!==ml) fail("Illegal invocation");
      // The older deviceType dictionary member is a selection hint.
      // Regardless of the requested device, report the CPU actually used.
      const device=options?.deviceType;
      if(device!==undefined&&!["cpu","gpu","npu"].includes(String(device)))fail("Unknown device type");
      const pref=String(options?.powerPreference ?? "default");
      if (!["default","high-performance","low-power"].includes(pref)) fail("Invalid power preference");
      if (typeof GPUDevice!=="undefined" && options instanceof GPUDevice)
        unsupported("GPU device sharing is unavailable");
      let lose;
      const lost=new Promise(resolve=>{lose=resolve;});
      return create(MLContext,contexts,{lost,lose,dead:false,owned:[],allocated:0,graphs:[]});
    }
  }
  // Operator capabilities are invariant within a realm. Return a fresh
  // Web IDL dictionary on every read, including its nested lists.
  const encodeLimits=JSON.stringify;
  let limitsTemplate;
  class MLContext {
    constructor() { illegal(); }
    get accelerated() { slot(contexts,this); return false; }
    get lost() { return slot(contexts,this).lost; }
    destroy() {
      const c=slot(contexts,this);
      if(c.dead)return;
      c.dead=true;
      for(const ref of c.owned) {
        const storage=ref.deref();
        if(storage)storage.data=null;
      }
      c.owned=[];
      c.allocated=0;
      for(const ref of c.graphs){ const g=ref.deref(); if(g) releaseGraph(g); }
      c.graphs=[];
      c.lose({message:"The context was destroyed"});
    }
    async createTensor(desc) {
      return newTensor(contextOf(this),describe(desc),null,!!desc.readable,!!desc.writable,false);
    }
    async createConstantTensor(desc,inputData) {
      return newTensor(contextOf(this),describe(desc),inputData,false,false,true);
    }
    async createExportableTensor(desc,device) {
      contextOf(this);
      unsupported("The CPU backend cannot export GPU tensors");
    }
    exportToGPU(value) {
      tensor(contextOf(this),value);
      unsupported("The CPU backend cannot share GPU buffers");
    }
    writeTensor(value,inputData) {
      const t=tensor(contextOf(this),value);
      if(!t.writable) fail("Tensor is not writable");
      const raw=view(inputData);
      if(raw.byteLength!==t.length)fail("Wrong tensor byte length");
      t.data.set(raw);
    }
    async readTensor(value,...args) {
      const t=tensor(contextOf(this),value);
      if(!t.readable) fail("Tensor is not readable");
      const output=args.length?view(args[0]):null;
      if(output&&output.byteLength<t.length)fail("Output buffer is too small");
      // Snapshot before the next write. Promise completion still checks
      // the resource lifetime and a caller-provided destination's bounds.
      const snapshot=t.data.slice();
      await Promise.resolve();
      if(!t.data||t.context.dead)invalid("Tensor was destroyed before the read completed");
      if(!output)return snapshot.buffer;
      if(output.byteLength<t.length)fail("Output buffer detached or resized during read");
      output.set(snapshot);
    }
    dispatch(graph,inputs,outputs) {
      dispatchGraph(contextOf(this),slot(graphs,graph),inputs,outputs);
    }
    opSupportLimits() {
      slot(contexts,this);
      if(limitsTemplate!==undefined)return limitsTemplate();
      const limits={preferredInputLayout:"nchw",maxTensorByteLength:MAX_BYTES,
        input:limit(all),constant:limit(all),output:limit(all)};
      for(const [name,fields]of operators){
        limits[name]={};
        for(const [key,values]of Object.entries(fields))limits[name][key]=limit(...values);
      }
      limitsTemplate=compileDictionary(encodeLimits(limits));
      return limits;
    }
  }
  class MLOperand {
    constructor(){illegal();}
    get dataType(){return slot(operands,this).dataType;}
    get shape(){return slot(operands,this).shape;}
  }
  class MLTensor {
    constructor(){illegal();}
    get dataType(){return slot(tensors,this).dataType;}
    get shape(){return slot(tensors,this).shape;}
    get constant(){return slot(tensors,this).constant;}
    get readable(){return slot(tensors,this).readable;}
    get writable(){return slot(tensors,this).writable;}
    destroy(){
      const t=slot(tensors,this);
      if(t.data){t.context.allocated-=t.data.byteLength;t.data=null;}
    }
  }
  function releaseGraph(g) {
    g.dead=true;
    g.sequence=[];g.uses.clear();g.inputs.clear();g.outputs.clear();
  }
  const cpuDevices=Object.freeze(["cpu"]);
  class MLGraph {
    constructor(){illegal();}
    get devices(){slot(graphs,this);return cpuDevices;}
    destroy(){
      const g=slot(graphs,this);
      releaseGraph(g);
    }
  }
  class MLGraphBuilder {
    constructor(context) { builders.set(this,{context:contextOf(context),built:false}); }
    input(name,desc) {
      const b=active(this);
      if(arguments.length<2)fail("Missing input descriptor");
      name=String(name).toWellFormed();
      if(!name.length)fail("Input must have a name");
      return operand(b,describe(desc),{name});
    }
    constant(first,...rest) {
      const b=active(this);
      if(!rest.length) {
        const t=tensor(b.context,first);
        if(!t.constant)fail("Expected a constant tensor");
        return operand(b,descriptor(t.dataType,t.shape),{constant:t.data.slice()});
      }
      if(typeof first==="string"){
        const v=numericValue(first,rest[0]);
        const raw=new typed[first]([v]);
        return operand(b,descriptor(first,[]),{constant:bytes(raw.buffer)});
      }
      const d=describe(first), source=rest[0];
      if(ArrayBuffer.isView(source) && !(source instanceof DataView) && !(source instanceof Uint8Array) &&
         !(source instanceof typed[d.dataType]) && !(d.dataType==="float16" && source instanceof Uint16Array))
        fail("Constant array type does not match the descriptor");
      return operand(b,d,{constant:takeData(d,source)});
    }
    async build(outputs) {
      const b=active(this), graph=compile(b,outputs);
      b.built=true;
      const c=b.context;
      if((c.graphs.length&127)===127)c.graphs=c.graphs.filter(ref=>ref.deref()?.dead===false);
      c.graphs.push(new WeakRef(graph));
      return create(MLGraph,graphs,graph);
    }
  }
  const ml=Object.create(ML.prototype);
  const api={ML,MLContext,MLTensor,MLOperand,MLGraphBuilder,MLGraph};
  for(const [name,Ctor] of Object.entries(api)) {
    const proto=Ctor.prototype;
    define(proto,Symbol.toStringTag,{value:name,configurable:true});
    for(const key of Object.getOwnPropertyNames(proto)) {
      if(key!=="constructor") define(proto,key,{enumerable:true});
    }
  }
  function limit(types,min=0,max=RANK) {
    return {dataTypes:Array.from(types),rankRange:{min,max}};
  }
  function register(name,length,fields,fn) {
    operators.set(name,fields);
    const method={ [name](...args) {
      if (args.length<length) fail("Insufficient arguments");
      return fn(active(this),...args);
    }}[name];
    define(method,"length",{value:length,configurable:true});
    define(MLGraphBuilder.prototype,name,{value:method,configurable:true,enumerable:true,writable:true});
  }
  function result(b,op,inputs,type,dims,params,options) {
    const d=descriptor(type,dims,options);
    const program=JSON.stringify({op,inputs:inputs.map(info),output:info(d),options:params});
    return operand(b,d,{op,inputs,program});
  }
  function check(b,x,types,opts,min=0,max=RANK) {
    const d=sourceOf(b,x,opts);
    if(!types.includes(d.dataType))fail("Input data type is not supported",opts);
    if(d.shape.length<min || d.shape.length>max)fail("Unsupported input rank",opts);
    return d;
  }
  function finite(value,options) {
    const n=+value;
    if(!Number.isFinite(n))fail("Expected a finite number",options);
    return n;
  }
  function axisOf(x,value,options) {
    const axis=count(value,options);
    if(axis>=x.shape.length)fail("Axis outside operand rank",options);
    return axis;
  }
  function axesOf(x,values,options) {
    if(values===undefined)return x.shape.map((_,i)=>i);
    const axes=sequence(values,options);
    if(axes.some(i=>i>=x.shape.length) || new Set(axes).size!==axes.length)fail("Invalid or duplicate axis",options);
    return axes;
  }
  function broadcast(x,y,options) {
    const n=Math.max(x.length,y.length);
    const shape=new Array(n);
    for(let i=1;i<=n;i++) {
      const a=x[x.length-i]??1, b=y[y.length-i]??1;
      if(a!==b && a!==1 && b!==1)fail("Incompatible broadcast shapes",options);
      shape[n-i]=Math.max(a,b);
    }
    return shape;
  }
  function unary(name,types,configure=()=>({})) {
    register(name,1,{input:[types],output:[types]},(b,x,opts)=>{
      const input=check(b,x,types,opts);
      return result(b,name,[input],input.dataType,input.shape,configure(opts||{},input),opts);
    });
  }
  unary("identity",all);
  for(const name of ["abs","neg","sign","relu"]) unary(name,numeric);
  for(const name of ["ceil","cos","erf","exp","floor","log","reciprocal","roundEven","sin","sqrt",
                     "tan","gelu","hardSwish","sigmoid","softplus","softsign","tanh"]) unary(name,floats);
  unary("elu",floats,o=>({alpha:finite(o.alpha??1,o)}));
  unary("leakyRelu",floats,o=>({alpha:finite(o.alpha??0.01,o)}));
  unary("hardSigmoid",floats,o=>({alpha:finite(o.alpha??0.2,o),beta:finite(o.beta??0.5,o)}));
  unary("linear",floats,o=>({alpha:finite(o.alpha??1,o),beta:finite(o.beta??0,o)}));
  unary("clamp",[...numeric,"uint32","int8","uint8"],(o,x)=>{
    const value=k=>o[k]===undefined?undefined:numericValue(x.dataType,o[k],o);
    const minValue=value("minValue"),maxValue=value("maxValue");
    if(minValue>maxValue)fail("Invalid clamp bounds",o);
    return {minValue:Number.isNaN(minValue)?undefined:encodedNumber(minValue),
            maxValue:Number.isNaN(maxValue)?undefined:encodedNumber(maxValue)};
  });
  for(const name of ["isNaN","isInfinite","logicalNot"]){
    const types=name==="logicalNot"?logical:floats;
    register(name,1,{a:[types],output:[logical]},(b,x,o)=>{
      const a=check(b,x,types,o);
      return result(b,name,[a],"uint8",a.shape,{},o);
    });
  }
  register("cast",2,{input:[all],output:[all]},(b,x,type,o)=>{
    const a=check(b,x,all,o);
    return result(b,"cast",[a],String(type),a.shape,{},o);
  });
  for(const name of ["add","sub","mul","div","max","min","pow",
      "equal","notEqual","greater","greaterOrEqual","lesser","lesserOrEqual",
      "logicalAnd","logicalOr","logicalXor","prelu"]){
    const comparison=["equal","notEqual","greater","greaterOrEqual","lesser","lesserOrEqual"].includes(name);
    const boolean=name.startsWith("logical");
    const types=boolean?logical:name==="prelu"?floats:comparison?all:[...numeric,"uint32"];
    const fields=name==="prelu"?{input:[types],slope:[types],output:[types]}:
      {a:[types],b:[types],output:[comparison||boolean?logical:types]};
    register(name,2,fields,(b,x,y,o)=>{
      const a=check(b,x,types,o), other=check(b,y,types,o);
      if(a.dataType!==other.dataType)fail("Operands must have the same data type",o);
      const dims=broadcast(a.shape,other.shape,o);
      return result(b,name,[a,other],comparison||boolean?"uint8":a.dataType,dims,{},o);
    });
  }
  register("where",3,{condition:[logical],trueValue:[all],falseValue:[all],output:[all]},(b,x,y,z,o)=>{
    const m=check(b,x,logical,o), a=check(b,y,all,o), c=check(b,z,all,o);
    if(a.dataType!==c.dataType)fail("Alternatives must have the same type",o);
    return result(b,"where",[m,a,c],a.dataType,broadcast(m.shape,broadcast(a.shape,c.shape,o),o),{},o);
  });
  for(const name of ["reduceL1","reduceL2","reduceLogSum","reduceLogSumExp","reduceMax","reduceMean",
                      "reduceMin","reduceProduct","reduceSum","reduceSumSquare","argMin","argMax"]){
    const arg=name==="argMin"||name==="argMax";
    const types=arg?all:["reduceL2","reduceLogSum","reduceLogSumExp","reduceMean"].includes(name)?floats:numeric;
    const out=arg?["int32","int64"]:types;
    register(name,arg?2:1,{input:[types,arg?1:0],output:[out]},(b,x,v,options)=>{
      const o=(arg?options:v)||{};
      const a=check(b,x,types,o,arg?1:0);
      const axes=arg?[axisOf(a,v,o)]:axesOf(a,o.axes,o);
      const type=arg?String(o.outputDataType??"int32"):a.dataType;
      if(!out.includes(type))fail("Unsupported index type",o);
      const dims=o.keepDimensions?a.shape.map((d,i)=>axes.includes(i)?1:d):a.shape.filter((_,i)=>!axes.includes(i));
      return result(b,name,[a],type,dims,{axes},o);
    });
  }
  for(const name of ["softmax","cumulativeSum"]){
    const types=name==="softmax"?floats:numeric;
    register(name,2,{input:[types,1],output:[types,1]},(b,x,axis,o)=>{
      const a=check(b,x,types,o,1);
      return result(b,name,[a],a.dataType,a.shape,{axes:[axisOf(a,axis,o)],
        exclusive:!!o?.exclusive,reversed:!!o?.reversed},o);
    });
  }
  register("reshape",2,{input:[all],output:[all]},(b,x,shape,o)=>{
    const a=check(b,x,all,o), d=descriptor(a.dataType,shape,o);
    if(d.length!==a.length)fail("A reshape must preserve element count",o);
    return result(b,"reshape",[a],a.dataType,d.shape,{},o);
  });
  register("expand",2,{input:[all],output:[all]},(b,x,shape,o)=>{
    const a=check(b,x,all,o), dims=sequence(shape,o);
    if(!sameShape(dims,broadcast(a.shape,dims,o)))fail("Cannot expand to the requested shape",o);
    return result(b,"expand",[a],a.dataType,dims,{},o);
  });
  register("transpose",1,{input:[all],output:[all]},(b,x,o)=>{
    const a=check(b,x,all,o);
    const axes=o?.permutation===undefined?axesOf(a).reverse():axesOf(a,o.permutation,o);
    if(axes.length!==a.shape.length)fail("A permutation must include every axis",o);
    return result(b,"transpose",[a],a.dataType,axes.map(i=>a.shape[i]),{axes},o);
  });
  unary("reverse",all,(o,a)=>({axes:axesOf(a,o.axes,o)}));
  register("slice",3,{input:[all],output:[all]},(b,x,starts,sizes,opts)=>{
    const o=opts||{}, a=check(b,x,all,o);
    starts=sequence(starts,o);sizes=sequence(sizes,o);
    const strides=o.strides===undefined?a.shape.map(()=>1):sequence(o.strides,o);
    if([strides,starts,sizes].some(s=>s.length!==a.shape.length))fail("Slice vector length must match input rank",o);
    const dims=a.shape.map((d,i)=>{
      if(!strides[i] || !sizes[i] || strides[i]>sizes[i] || starts[i]+sizes[i]>d) fail("Invalid slice bounds",o);
      return Math.ceil(sizes[i]/strides[i]);
    });
    return result(b,"slice",[a],a.dataType,dims,{starts,strides},o);
  });
  register("tile",2,{input:[all],output:[all]},(b,x,repetitions,o)=>{
    const a=check(b,x,all,o), reps=sequence(repetitions,o);
    if(reps.length!==a.shape.length)fail("Repetitions must match input rank",o);
    return result(b,"tile",[a],a.dataType,a.shape.map((d,i)=>d*reps[i]),{},o);
  });
  register("triangular",1,{input:[all,2],output:[all,2]},(b,x,o)=>{
    const a=check(b,x,all,o,2);
    const diagonal=Math.trunc(finite(o?.diagonal??0,o));
    if(diagonal< -2147483648 || diagonal>2147483647)fail("Diagonal out of range",o);
    return result(b,"triangular",[a],a.dataType,a.shape,{diagonal,upper:!!(o?.upper??true)},o);
  });
  register("pad",3,{input:[numeric],output:[numeric]},(b,x,begin,end,o)=>{
    const a=check(b,x,numeric,o), starts=sequence(begin,o), ends=sequence(end,o);
    const mode=String(o?.mode??"constant");
    if(!["constant","edge","reflection"].includes(mode))fail("Unknown padding mode",o);
    if(starts.length!==a.shape.length || ends.length!==a.shape.length)fail("Padding must match input rank",o);
    const dims=a.shape.map((d,i)=>{
      if(mode==="reflection" && (starts[i]>=d || ends[i]>=d))fail("Reflected width out of range",o);
      return d+starts[i]+ends[i];
    });
    const value=numericValue(a.dataType,o?.value??0,o);
    return result(b,"pad",[a],a.dataType,dims,{starts,mode,value:encodedNumber(value)},o);
  });
  register("concat",2,{inputs:[all,1],output:[all,1]},(b,inputs,v,o)=>{
    const args=Array.from(inputs,x=>check(b,x,all,o,1));
    if(!args.length||args.length>256)fail("Expected one to 256 operands",o);
    const a=args[0], axis=axisOf(a,v,o), shape=a.shape.slice();
    shape[axis]=0;
    for(const input of args) {
      if(a.dataType!==input.dataType || a.shape.length!==input.shape.length ||
         a.shape.some((d,i)=>i!==axis && input.shape[i]!==d))fail("Incompatible concatenation",o);
      shape[axis]+=input.shape[axis];
    }
    return result(b,"concat",args,a.dataType,shape,{axis},o);
  });
  register("split",2,{input:[all,1],outputs:[all,1]},(b,x,splits,o)=>{
    const a=check(b,x,all,o,1), axis=axisOf(a,o?.axis??0,o), length=a.shape[axis];
    let parts;
    if(typeof splits==="number"){
      const n=count(splits,o);
      if(n===0 || n>8192 || length%n)fail("Invalid split count",o);
      parts=Array(n).fill(length/n);
    }else{
      parts=Array.from(splits,n=>count(n,o));
      if(parts.length>8192||parts.some(n=>!n)||parts.reduce((i,j)=>i+j,0)!==length)fail("Invalid split sizes",o);
    }
    let offset=0;
    return parts.map(n=>{
      const shape=a.shape.slice();
      shape[axis]=n;
      const part=result(b,"split",[a],a.dataType,shape,{axis,offset},o);
      offset+=n;
      return part;
    });
  });

  extend({register,check,result,sequence,count,finite,fail,axisOf,axesOf,broadcast,sameShape,floats,numeric,all,descriptor});
  return {...api,ml};
})
