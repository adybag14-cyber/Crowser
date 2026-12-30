(host)=>{
 "use strict";
 const deadlines=new WeakMap(), secret=Symbol();
 class IdleDeadline {
   constructor(...args){
     if(args[0]!==secret)throw new TypeError("Illegal constructor");
     deadlines.set(this,args[1]);
   }
   get didTimeout(){return value(this)===0}
   timeRemaining(){return host("remaining",value(this))}
 }
 function value(obj){
   if(!deadlines.has(obj))throw new TypeError("Illegal invocation");
   return deadlines.get(obj);
 }
 Object.defineProperties(IdleDeadline.prototype,{
    [Symbol.toStringTag]:{value:"IdleDeadline",configurable:true},
    didTimeout:{enumerable:true},timeRemaining:{enumerable:true}
 });
 function requestIdleCallback(cb,options={}){
   if(typeof cb!=="function")throw new TypeError("An idle callback is required");
   if(options!=null&&Object(options)!==options)throw new TypeError("Expected idle options");
   const timeout=options?.timeout>>>0;
   return host("enqueue",end=>cb(new IdleDeadline(secret,end)),timeout);
 }
 function cancelIdleCallback(id){
   if(arguments.length<1)throw new TypeError("Expected a callback handle");
   host("cancel",id>>>0);
 }
 return {IdleDeadline,requestIdleCallback,cancelIdleCallback};
}
