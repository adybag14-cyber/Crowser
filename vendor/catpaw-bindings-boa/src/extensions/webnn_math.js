((kit)=>{
  "use strict";
  const {register,check,result,sequence,count,finite,fail,axisOf,axesOf,broadcast,sameShape,floats,numeric,all,descriptor}=kit;
  function matching(b,v,a,opts,min=0,max=8) {
    return check(b,v,[a.dataType],opts,min,max);
  }
  function parameter(b,inputs,x,shape,o) {
    if (x===undefined) return null;
    const p=matching(b,x,inputs[0],o);
    if (!sameShape(shape,p.shape))fail("Incorrect parameter shape",o);
    return inputs.push(p)-1;
  }
  function epsilon(o) {
    const e=finite(o?.epsilon??1e-5,o);
    if(e<0)fail("Negative epsilon",o);
    return e;
  }
  function imageLayout(value,opts) {
    const layout=String(value??"nchw");
    if(layout!=="nchw" && layout!=="nhwc")fail("Unknown image layout",opts);
    return layout;
  }
  function vector(v,fallback,length,o,allowZero=false) {
    const a=v===undefined?fallback:sequence(v,o);
    if(a.length!==length || (!allowZero && a.includes(0)))fail("Invalid option dimensions",o);
    return a;
  }
  function dim(x,o) {
    if(!Number.isSafeInteger(x) || x<=0 || x>4294967295)fail("Invalid spatial size",o);
    return x;
  }
  const matrix=[floats,2,2];
  register("matmul",2,{a:[floats,2],b:[floats,2],output:[floats,2]},(b,x,y,o)=>{
    const a=check(b,x,floats,o,2), c=matching(b,y,a,o,2);
    if(a.shape.at(-1)!==c.shape.at(-2))fail("Inner matrix dimensions differ",o);
    const outer=broadcast(a.shape.slice(0,-2),c.shape.slice(0,-2),o);
    const shape=outer.concat(a.shape.at(-2),c.shape.at(-1));
    return result(b,"matmul",[a,c],a.dataType,shape,{alpha:1,beta:0},o);
  });
  register("gemm",2,{a:matrix,b:matrix,c:[floats,0,2],output:matrix},(b,x,y,options)=>{
    const o=options||{};
    const a=check(b,x,floats,o,2,2), c=matching(b,y,a,o,2,2);
    const args=[a,c], at=!!o.aTranspose, bt=!!o.bTranspose;
    if(a.shape[at?0:1]!==c.shape[bt?1:0])fail("Inner GEMM dimensions differ",o);
    const dims=[a.shape[at?1:0],c.shape[bt?0:1]];
    if(o.c!==undefined){
      const bias=matching(b,o.c,a,o,0,2);
      if(!sameShape(dims,broadcast(dims,bias.shape,o)))fail("GEMM bias must broadcast to its output",o);
      args.push(bias);
    }
    const alpha=finite(o.alpha??1,o),beta=finite(o.beta??1,o);
    return result(b,"gemm",args,a.dataType,dims,{at,bt,alpha,beta},o);
  });
  const vec=[floats,1,1];
  register("batchNormalization",3,{input:[floats,1],mean:vec,variance:vec,scale:vec,bias:vec,output:[floats,1]},
    (b,x,m,v,o)=>{
      const input=check(b,x,floats,o,1), axis=axisOf(input,o?.axis??1,o), args=[input], shape=[input.shape[axis]];
      if(m===undefined || v===undefined)fail("Expected mean and variance",o);
      parameter(b,args,m,shape,o);parameter(b,args,v,shape,o);
      const scale=parameter(b,args,o?.scale,shape,o),bias=parameter(b,args,o?.bias,shape,o);
      return result(b,"batchNormalization",args,input.dataType,input.shape,{axis,scale,bias,epsilon:epsilon(o)},o);
    });
  const image=[floats,4,4];
  register("instanceNormalization",1,{input:image,scale:vec,bias:vec,output:image},(b,x,o)=>{
    const a=check(b,x,floats,o,4,4),args=[a], layout=imageLayout(o?.layout,o);
    const axis=layout.indexOf("c"), shape=[a.shape[axis]];
    const axes=[layout.indexOf("h"),layout.indexOf("w")];
    const scale=parameter(b,args,o?.scale,shape,o),bias=parameter(b,args,o?.bias,shape,o);
    return result(b,"instanceNormalization",args,a.dataType,a.shape,{axis,axes,scale,bias,epsilon:epsilon(o)},o);
  });
  register("layerNormalization",1,{input:[floats],scale:[floats],bias:[floats],output:[floats]},(b,x,o)=>{
    const a=check(b,x,floats,o),args=[a];
    const axes=o?.axes===undefined?axesOf(a).slice(1):axesOf(a,o.axes,o);
    const shape=axes.map(k=>a.shape[k]);
    const scale=parameter(b,args,o?.scale,shape,o),bias=parameter(b,args,o?.bias,shape,o);
    return result(b,"layerNormalization",args,a.dataType,a.shape,{axes,scale,bias,epsilon:epsilon(o)},o);
  });
  for (const op of ["conv2d","convTranspose2d","averagePool2d","maxPool2d","l2Pool2d"]) {
    const convolution=op.startsWith("conv"),transpose=op==="convTranspose2d";
    const types=op==="maxPool2d"?[...floats,"int8","uint8","int32","uint32"]:floats;
    const fields={input:[types,4,4],output:[types,4,4]};
    if(convolution){fields.filter=image;fields.bias=vec;}
    register(op,convolution?2:1,fields,(b,x,operand,options)=>{
      const o=(convolution?options:operand)||{};
      const a=check(b,x,types,o,4,4),args=[a],layout=imageLayout(convolution?o.inputLayout:o.layout,o);
      const shape=a.shape.slice(), ci=layout.indexOf("c"),hi=layout.indexOf("h"),wi=layout.indexOf("w");
      const inChannels=shape[ci];
      const padding=vector(o.padding,[0,0,0,0],4,o,true);
      const strides=vector(o.strides,[1,1],2,o), dilations=vector(o.dilations,[1,1],2,o);
      let window,filterLayout,groups=1;
      if(convolution){
        const filter=matching(b,operand,a,o,4,4);
        args.push(filter);
        groups=count(o.groups??1,o);
        filterLayout=String(o.filterLayout??(transpose?"iohw":"oihw"));
        const valid=transpose?["iohw","hwoi","ohwi"]:["oihw","hwio","ohwi","ihwo"];
        if(!valid.includes(filterLayout))fail("Unknown filter layout",o);
        const channels=k=>filter.shape[filterLayout.indexOf(k)];
        if(!groups || (!transpose && inChannels%groups!==0) || channels("i")!==(transpose?inChannels:inChannels/groups))
          fail("Invalid grouped convolution input channels",o);
        shape[ci]=dim(channels("o")*(transpose?groups:1),o);
        if(shape[ci]%groups)fail("Incompatible output channels",o);
        window=[channels("h"),channels("w")];
        parameter(b,args,o.bias,[shape[ci]],o);
      }else{
        window=vector(o.windowDimensions,[shape[hi],shape[wi]],2,o);
      }
      if(!transpose){
        const padded=a.shape.slice();
        padded[hi]=dim(shape[hi]+padding[0]+padding[1],o);
        padded[wi]=dim(shape[wi]+padding[2]+padding[3],o);
        descriptor(a.dataType,padded,o);
      }
      const explicit=(!convolution || transpose) && o.outputSizes!==undefined?vector(o.outputSizes,null,2,o):null;
      const extra=transpose?vector(o.outputPadding,[0,0],2,o,true):null;
      const rounding=convolution?"floor":String(o.outputShapeRounding??"floor");
      if(rounding!=="floor" && rounding!=="ceil")fail("Invalid pool rounding",o);
      for(let k=0;k<2;k++){
        const index=k===0?hi:wi;
        const extent=dim((window[k]-1)*dilations[k]+1,o);
        const pad=padding[k*2]+padding[k*2+1];
        let size;
        if(transpose){
          const base=(a.shape[index]-1)*strides[k]+extent-pad;
          size=explicit?explicit[k]:base+extra[k];
          if(size<base || size>=base+strides[k])fail("Invalid transposed output size",o);
        }else{
          const length=1+(a.shape[index]+pad-extent)/strides[k];
          if(!Number.isFinite(length) || length<=0)fail("Invalid output size",o);
          size=explicit?explicit[k]:Math[rounding](length);
          if(size!==Math.floor(length) && size!==Math.ceil(length))fail("Invalid pool output size",o);
        }
        shape[index]=dim(size,o);
        if(!convolution){
          const length=a.shape[index], before=padding[2*k], after=padding[2*k+1];
          // Each output needs at least one tap in the original image,
          // including rounded-up windows at the end of an axis.
          if(before>=extent || after>=extent || dilations[k]>length ||
             extent>length+pad || (size-1)*strides[k]>=length+before)
            fail("The pooling window does not overlap the image",o);
        }
        const bound=transpose?shape[index]:a.shape[index]+pad;
        if(strides[k]>bound || dilations[k]>bound)fail("Stride or dilation exceeds its spatial extent",o);
      }
      return result(b,op,args,a.dataType,shape,{layout,filterLayout,groups,window,padding,strides,dilations},o);
    });
  }
})
