(host)=>{
  "use strict";
  const error=()=>{throw new TypeError("Illegal invocation")};
  function count(value,n=1){
    if(value<n)throw new TypeError("Missing required arguments");
  }
  class TrustedHTML{
    constructor(){error()}
    toString(){return host("read",this,0)}
    toJSON(){return host("read",this,0)}
  }
  class TrustedScript{
    constructor(){error()}
    toString(){return host("read",this,1)}
    toJSON(){return host("read",this,1)}
  }
  class TrustedScriptURL{
    constructor(){error()}
    toString(){return host("read",this,2)}
    toJSON(){return host("read",this,2)}
  }
  class TrustedHTMLParserOptions{constructor(){error()}}
  class TrustedTypePolicy{
    constructor(){error()}
    get name(){return host("name",this)}
    createHTML(input,...args){
      count(arguments.length);
      return host("create",this,0,TrustedHTML.prototype,input,...args);
    }
    createScript(input,...args){
      count(arguments.length);
      return host("create",this,1,TrustedScript.prototype,input,...args);
    }
    createScriptURL(input,...args){
      count(arguments.length);
      return host("create",this,2,TrustedScriptURL.prototype,input,...args);
    }
  }
  if(typeof document!=="undefined"){
    Object.defineProperty(TrustedTypePolicy.prototype,"createParserOptions",{
      configurable:true,writable:true,enumerable:true,
      value:function createParserOptions(options={},...args){
        return host("parserOptions",this,TrustedHTMLParserOptions.prototype,options,...args);
      }
    });
  }
  const secret=Symbol();
  function check(owner){if(owner!==trustedTypes)error()}
  class TrustedTypePolicyFactory{
    constructor(...args){if(args[0]!==secret)error()}
    createPolicy(name,options={}){
      check(this);
      count(arguments.length);
      if(typeof name==="symbol")throw new TypeError("Bad policy name");
      const text=String(name);
      if(options!=null && Object(options)!==options)throw new TypeError("Expected a policy dictionary");
      const read=(key)=>{
        const f=options?.[key];
        if(f!==undefined && typeof f!=="function")throw new TypeError("Bad policy callback");
        return f;
      };
      return host("policy",text,TrustedTypePolicy.prototype,read("createHTML"),read("createScript"),read("createScriptURL"),read("createParserOptions"));
    }
    get defaultPolicy(){check(this);return host("default")}
    get emptyHTML(){check(this);return emptyHTML}
    get emptyScript(){check(this);return emptyScript}
    getAttributeType(tag,attribute,elementNs=undefined,attributeNs=undefined){
      check(this);
      count(arguments.length,2);
      return host("getAttributeType",tag,attribute,elementNs,attributeNs);
    }
    getPropertyType(tag,property,elementNs=undefined){
      check(this);
      count(arguments.length,2);
      return host("getPropertyType",tag,property,elementNs);
    }
    isHTML(value){check(this);count(arguments.length);return host("is",value,0)}
    isScript(value){check(this);count(arguments.length);return host("is",value,1)}
    isScriptURL(value){check(this);count(arguments.length);return host("is",value,2)}
  }
  const emptyHTML=host("empty",null,0,TrustedHTML.prototype);
  const emptyScript=host("empty",null,1,TrustedScript.prototype);
  const trustedTypes=new TrustedTypePolicyFactory(secret);
  for(const Ctor of [TrustedTypePolicyFactory,TrustedTypePolicy,TrustedHTMLParserOptions,TrustedHTML,TrustedScript,TrustedScriptURL]){
    Object.defineProperty(Ctor.prototype,Symbol.toStringTag,{value:Ctor.name,configurable:true});
    for(const key of Object.getOwnPropertyNames(Ctor.prototype)){
      if(key!=="constructor")Object.defineProperty(Ctor.prototype,key,{enumerable:true});
    }
  }
  return {TrustedTypePolicyFactory,TrustedTypePolicy,TrustedHTMLParserOptions,TrustedHTML,TrustedScript,TrustedScriptURL,trustedTypes};
}
