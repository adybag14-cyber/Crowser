// DOM and Web IDL members missing from the embedded engine. These additions
// stay within the document realm and never receive bindings to host services.
(() => {
  const define = (prototype, name, get, set) => {
    if (prototype && !(name in prototype))
      Object.defineProperty(prototype, name, { configurable:true, get, set });
  };
  const reflect = (prototype, name, attr = name) => {
    define(prototype, name, function() { return this.getAttribute(attr) ?? ''; },
        function(value) { this.setAttribute(attr, String(value)); });
  };
  const named = list => {
    list.item = i => list[i] ?? null;
    list.namedItem = key => list.find(e => e.id === key || e.name === key) ?? null;
    return list;
  };
  // Loading the offscreen constructor installs the transfer operation.
  const canvasProto = globalThis.HTMLCanvasElement?.prototype;
  define(canvasProto, "transferControlToOffscreen", function() {
    void globalThis.OffscreenCanvas;
    return Object.getOwnPropertyDescriptor(canvasProto,"transferControlToOffscreen")?.value;
  });
  const children = (e, elements) => named(Array.from(e.children).filter(c => elements.includes(c.localName)));
  define(globalThis.HTMLTableRowElement?.prototype, 'cells', function() {
    return children(this, ['th','td']);
  });
  define(globalThis.HTMLTableSectionElement?.prototype, 'rows', function() {
    return children(this, ['tr']);
  });
  define(globalThis.HTMLTableElement?.prototype, 'rows', function() {
    return named(Array.from(this.querySelectorAll('tr')).filter(tr => tr.closest('table') === this));
  });
  define(globalThis.HTMLTableElement?.prototype, 'tBodies', function() {
    return children(this, ['tbody']);
  });
  define(globalThis.HTMLTableRowElement?.prototype, 'rowIndex', function() {
    return this.closest('table')?.rows.indexOf(this) ?? -1;
  });
  define(globalThis.HTMLTableCellElement?.prototype, 'cellIndex', function() {
    return this.parentElement?.cells?.indexOf(this) ?? -1;
  });
  reflect(globalThis.HTMLLabelElement?.prototype,'htmlFor','for');
  define(globalThis.HTMLLabelElement?.prototype,'control',function() {
    return this.htmlFor ? document.getElementById(this.htmlFor) : this.querySelector('input,select,textarea,button,output');
  });
  for (const name of ['HTMLInputElement','HTMLButtonElement','HTMLTextAreaElement','HTMLSelectElement','HTMLOutputElement']) {
    define(globalThis[name]?.prototype,'labels',function() {
      return named(Array.from(this.ownerDocument.querySelectorAll('label')).filter(label =>
        label.hasAttribute('for') ? label.getAttribute('for') === this.id : label.contains(this)));
    });
  }
  reflect(globalThis.HTMLLinkElement?.prototype,'as');
  define(globalThis.HTMLImageElement?.prototype,'naturalWidth',()=>0);
  define(globalThis.HTMLImageElement?.prototype,'naturalHeight',()=>0);
  reflect(HTMLElement.prototype,'contentEditable','contenteditable');
  define(HTMLElement.prototype,'isContentEditable',function() {
    const a=this.closest('[contenteditable]');
    return !!a && a.getAttribute('contenteditable').toLowerCase() !== 'false';
  });
  for (const name of ['HTMLInputElement','HTMLTextAreaElement']) {
    const proto=globalThis[name]?.prototype;
    if (proto && !proto.setSelectionRange) {
      const values=new WeakMap();
      const selection=e=>values.get(e) ?? [e.value.length,e.value.length,'none'];
      for (const [i,prop] of ['selectionStart','selectionEnd','selectionDirection'].entries()){
        define(proto,prop,function(){return selection(this)[i]},function(x){
          const parts=selection(this); parts[i]=x;values.set(this,parts);
        });
      }
      proto.setSelectionRange=function(start,end,direction='none'){
        const stop=Math.max(0,Math.min(this.value.length,Number(end)));
        const parts=[Math.max(0,Math.min(stop,Number(start))),stop,direction];
        values.set(this,parts);
        for (const [i,prop] of ['selectionStart','selectionEnd','selectionDirection'].entries()){
          try {this[prop]=parts[i]} catch {}
        }
        this.dispatchEvent(new Event('select',{bubbles:true}));
      };
    }
  }
  if (!globalThis.visualViewport) {
    const viewport = new EventTarget();
    const fields={width:()=>innerWidth,height:()=>innerHeight,pageLeft:()=>scrollX,pageTop:()=>scrollY,
      offsetLeft:()=>0,offsetTop:()=>0,scale:()=>1};
    for(const [name,get] of Object.entries(fields)) define(viewport,name,get);
    define(globalThis,'visualViewport',()=>viewport);
  }
  if (!globalThis.TouchEvent) {
    globalThis.TouchEvent=class TouchEvent extends Event {
      constructor(type, options={}) {
        super(type, options);
        this.changedTouches=options.changedTouches??[];
        this.touches=options.touches??[];
        this.targetTouches=options.targetTouches??this.touches;
      }
    };
  }
  const match = globalThis.matchMedia?.bind(globalThis);
  const device={};
  if(match) {
    globalThis.matchMedia=query=>{
      const result=match(query), q=String(query).toLowerCase().replace(/\s/g,'');
      const entries = {
        '(prefers-color-scheme:dark)': device.dark, '(prefers-color-scheme:light)': !device.dark,
        '(prefers-reduced-motion:reduce)': device.reduce, '(prefers-reduced-motion:no-preference)': !device.reduce,
        'print': device.print, 'screen': !device.print
      };
      if (Object.hasOwn(entries,q)) {
        try { Object.defineProperty(result,'matches',{configurable:true,value:!!entries[q]}); } catch {}
      }
      return result;
    };
  }
  const override=(target,name,value)=>{
    if(value!==undefined && value!==null) {
      try {Object.defineProperty(target,name,{value,configurable:true});} catch {}
    }
  };
  Object.defineProperty(globalThis,'__crowserDevice',{value:options=>{
    const resized=options.width && (options.width!==innerWidth || options.height!==innerHeight);
    Object.assign(device,options);
    override(window,'innerWidth',options.width);
    override(window,'innerHeight',options.height);
    override(window,'devicePixelRatio',options.scale);
    if(window.screen){
      override(screen,'width',options.screenWidth??options.width);
      override(screen,'height',options.screenHeight??options.height);
    }
    override(navigator,'maxTouchPoints',options.touches);
    if(resized){
      dispatchEvent(new Event('resize'));
      visualViewport?.dispatchEvent(new Event('resize'));
    }
  }});
})();
