((read, check, custom) => {
  "use strict";
  const elements = new WeakMap(), cached = new WeakMap();
  class ValidityState {
    constructor() { throw new TypeError("Illegal constructor"); }
    get [Symbol.toStringTag]() { return "ValidityState"; }
  }
  const flags = ["valueMissing", "typeMismatch", "patternMismatch", "tooLong",
                 "tooShort", "rangeUnderflow", "rangeOverflow", "stepMismatch",
                 "badInput", "customError", "valid"];
  for (const [bit, name] of flags.entries()) {
    prop(ValidityState.prototype, name, function() {
      const state = read(elements.get(this))[1];
      return bit === 10 ? state === 0 : Boolean(state & (1 << bit));
    });
  }
  function prop(proto,key,get,set) {
    Object.defineProperty(get,"name",{value:"get "+key});
    if(set)Object.defineProperty(set,"name",{value:"set "+key});
    Object.defineProperty(proto,key,{get,set,configurable:true,enumerable:true});
  }
  function method(proto,key,fn) {
    Object.defineProperty(proto,key,{value:fn,configurable:true,enumerable:true,writable:true});
  }
  function install(proto, isInput) {
    prop(proto,"willValidate",function(){return read(this)[0];});
    prop(proto,"validationMessage",function(){return read(this)[2];});
    prop(proto,"validity",function(){return validity(this);});
    method(proto,"checkValidity",function checkValidity(){return check(this);});
    method(proto,"reportValidity",function reportValidity(){return check(this);});
    method(proto,"setCustomValidity",function setCustomValidity(message){
      if (!arguments.length) throw new TypeError("Expected a validation message");
      custom(this, message);
    });
    if (!isInput) return;
    const dateTypes = ["date", "month", "week", "time"];
    const numbers = [...dateTypes, "number", "range", "datetime-local"];
    const invalid = () => new DOMException("Operation not supported by this control","InvalidStateError");
    function isoWeek(d) {
      const thursday=new Date(d.getTime());
      thursday.setUTCDate(thursday.getUTCDate()+4-(thursday.getUTCDay()||7));
      const year=thursday.getUTCFullYear();
      const first=new Date(0);
      first.setUTCFullYear(year,0,1);
      const week=1+Math.floor((thursday-first)/604800000);
      return String(year).padStart(4,"0")+"-W"+String(week).padStart(2,"0");
    }
    function fromNumber(el, value) {
      const type=el.type;
      if (Math.abs(value) === Infinity) throw new TypeError("Expected a finite number");
      if (!numbers.includes(type)) throw invalid();
      if (Number.isNaN(value)) { el.value="";return; }
      if (!Number.isFinite(value)) throw new TypeError("Expected a finite number");
      if (type==="number" || type==="range"){el.value=String(value);return;}
      if (type==="month") {
        const n=Math.trunc(value), year=1970+Math.floor(n/12);
        el.value=year<=0 ? "" : String(year).padStart(4,"0")+"-"+String(1+(n%12+12)%12).padStart(2,"0");
        return;
      }
      if (type==="time") value = ((value % 86400000) + 86400000) % 86400000;
      const d=new Date(value);
      if (!Number.isFinite(d.getTime())){el.value="";return;}
      const iso=d.toISOString();
      const time=iso.slice(11,-1).replace(/\.000$/,"").replace(/(\.\d*?[1-9])0+$/,"$1").replace(/^(\d\d:\d\d):00$/,"$1");
      if (type==="time") el.value=time;
      else if(type==="week")el.value=isoWeek(d);
      else if(type==="date")el.value=iso.slice(0,10);
      else el.value=iso.slice(0,11)+time;
    }
    prop(proto,"valueAsNumber",function(){return read(this)[3];},function(x){fromNumber(this,Number(x));});
    prop(proto,"valueAsDate",function(){
      read(this);
      if(!dateTypes.includes(this.type))return null;
      const n=this.valueAsNumber;
      if (!Number.isFinite(n)) return null;
      if (this.type!=="month") return new Date(n);
      const d=new Date(0); d.setUTCMonth(n);return d;
    },function(value){
      if (!dateTypes.includes(this.type))throw invalid();
      if (value===null){this.value="";return;}
      const n=Date.prototype.getTime.call(value);
      if (this.type==="time") fromNumber(this,(n%86400000+86400000)%86400000);
      else if(this.type==="month") fromNumber(this,(value.getUTCFullYear()-1970)*12+value.getUTCMonth());
      else fromNumber(this,n);
    });
    function bound(el,name) {
      if(!el.hasAttribute(name)) return el.type==="range"?(name==="min"?0:100):NaN;
      const kind=el.type;
      const temp=el.ownerDocument.createElement("input");
      temp.type=kind==="range"?"number":kind;
      temp.value=el.getAttribute(name);
      return temp.valueAsNumber;
    }
    function step(el,count){
      const [,,,value,amount,base]=read(el);
      if (!numbers.includes(el.type) || !Number.isFinite(amount))throw invalid();
      const min=bound(el,"min"), max=bound(el,"max");
      if (min>max) return;
      const last=Number.isFinite(value)?value:0;
      const q=(last-base)/amount;
      let next;
      if(Math.abs(q-Math.round(q))>1e-8){
        next=(count>=0?Math.ceil(q):Math.floor(q))*amount+base;
      }else next=base+(Math.round(q)+count)*amount;
      if(next<min)next=base+Math.ceil((min-base)/amount)*amount;
      if(next>max)next=base+Math.floor((max-base)/amount)*amount;
      if(next<min||next>max || Number.isFinite(value) && (count>0&&next<last||count<0&&next>last))return;
      fromNumber(el,Number(next.toPrecision(15)));
    }
    method(proto,"stepUp",function stepUp(n=1){step(this,n|0);});
    method(proto,"stepDown",function stepDown(n=1){step(this,-(n|0));});
  }
  function validity(element) {
    if (!cached.has(element)) {
      read(element);
      const result = Object.create(ValidityState.prototype);
      elements.set(result, element);
      cached.set(element, result);
    }
    return cached.get(element);
  }
  return {ValidityState, install, validity};
})
