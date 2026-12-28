(proto, name, selectionChanged) => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable: true, get, set });
  };
  const named = (list) => {
    list.item = (i) => list[i] ?? null;
    list.namedItem = (key) => list.find((e) => e.id === key || e.name === key) ?? null;
    return list;
  };
  define(proto, "labels", function () {
    if (name === "HTMLInputElement" && this.type === "hidden") return null;
    return named(
      Array.from(this.ownerDocument.querySelectorAll("label")).filter((label) =>
        label.hasAttribute("for") ? label.getAttribute("for") === this.id : label.contains(this),
      ),
    );
  });

  if (name === "HTMLInputElement" || name === "HTMLTextAreaElement") {
    const input = name === "HTMLInputElement";
    if (input) {
      define(proto, "indeterminate", function() {
        return selectionChanged(this, null, undefined);
      }, function(v) {
        selectionChanged(this, null, Boolean(v));
      });
      define(proto, "list", function() {
        if (["hidden","password","checkbox","radio","file","submit","image","reset","button"].includes(this.type)) return null;
        const key = this.getAttribute("list");
        if (!key) return null;
        const root = this.getRootNode();
        const match = typeof root.getElementById === "function"
          ? root.getElementById(key)
          : [root, ...root.querySelectorAll("[id]")].find(n => n.id === key);
        return match?.localName === "datalist" && match.namespaceURI === "http://www.w3.org/1999/xhtml" ? match : null;
      });
    }
    const selectable = e => !input || ["text","search","url","tel","password"].includes(e.type);
    const state = {
      get(e) { return selectionChanged(e); },
      set(e, [a,b,direction]) { selectionChanged(e,a,b,direction); }
    };
    const value = Object.getOwnPropertyDescriptor(proto, "value");
    function get(e) {
      const current = value.get.call(e);
      const parts = state.get(e) || [0,0,"none"];
      parts[0] = Math.min(parts[0],current.length);
      parts[1] = Math.min(parts[1],current.length);
      return parts;
    }
    function check(e) {
      if (!selectable(e)) throw new DOMException("This control has no text selection","InvalidStateError");
    }
    function update(e, start, end, direction) {
      check(e);
      const length=value.get.call(e).length;
      end=Math.min(end>>>0,length);
      start=Math.min(start>>>0,end);
      if (direction!=="forward" && direction!=="backward") direction="none";
      const [a,b,d]=get(e);
      state.set(e,[start,end,direction]);
      if (a===start && b===end && d===direction) return;
      selectionChanged(e,true);
    }
    Object.defineProperty(proto,"value",{...value,set(v) {
      const before=value.get.call(this);
      value.set.call(this,v);
      const after=value.get.call(this);
      if (before!==after && selectable(this)) {
        state.set(this,[after.length,after.length,"none"]);
        if (this.ownerDocument.activeElement===this) selectionChanged(this,false);
      }
    }});
    for (const [index,prop] of ["selectionStart","selectionEnd","selectionDirection"].entries()) {
      Object.defineProperty(proto,prop,{
        configurable:true, enumerable:true,
        get() { return selectable(this)?get(this)[index]:null; },
        set(v) {
          check(this);
          let [start,end,direction]=get(this);
          if (index===0) { start=v>>>0; end=Math.max(start,end); }
          if (index===1) end=v>>>0;
          if (index===2) direction=String(v);
          update(this,start,end,direction);
        }
      });
    }
    const methods={
      select() {
        if (selectable(this)) update(this,0,this.value.length,"none");
      },
      setSelectionRange(start,end,direction="none") {
        if (arguments.length<2) throw new TypeError("Expected selection start and end");
        update(this,start,end,String(direction));
      },
      setRangeText(replacement) {
        if (!arguments.length || arguments.length===2) throw new TypeError("Expected one or at least three arguments");
        check(this);
        const [a,b]=get(this);
        let start=arguments.length===1?a:arguments[1]>>>0;
        let end=arguments.length===1?b:arguments[2]>>>0;
        const mode=arguments[3]===undefined?"preserve":String(arguments[3]);
        if (!["preserve","select","start","end"].includes(mode)) throw new TypeError("Unknown selection mode");
        if (start>end) throw new DOMException("End precedes start","IndexSizeError");
        const text=this.value;
        start=Math.min(start,text.length);end=Math.min(end,text.length);
        const inserted=String(replacement);
        this.value=text.slice(0,start)+inserted+text.slice(end);
        const finish=start+inserted.length;
        let from=start,to=finish;
        if (mode==="end") from=finish;
        if (mode==="start") to=start;
        if (mode==="preserve") {
          const delta=finish-end;
          from=a>end?a+delta:a>start?start:a;
          to=b>end?b+delta:b>start?finish:b;
        }
        update(this,from,to,"none");
      }
    };
    Object.defineProperties(proto,Object.getOwnPropertyDescriptors(methods));
  }
};
