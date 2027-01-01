(templateHost => {
  "use strict";
  const element = Element.prototype;
  const append = [element.appendHTML,element.appendHTMLUnsafe];
  const html = "http://www.w3.org/1999/xhtml";
  function install(proto,position,unsafe) {
    const adjacent = position !== "append" && position !== "prepend";
    const key = position + "HTML" + (unsafe ? "Unsafe" : "");
    const native = proto[key];
    const methods = {
      [key](markup,options = undefined) {
        if (!proto.isPrototypeOf(this) || !arguments.length) throw new TypeError("Invalid HTML insertion");
        const parent = adjacent ? this.parentNode : this;
        if (!parent) return;
        const template = parent.nodeType === 11 && !(parent instanceof ShadowRoot) ? templateHost(parent) : null;
        const context = template || (parent instanceof ShadowRoot ? parent.host : parent);
        if (!context || context.nodeType !== 1 || (context.namespaceURI === html && context.localName === "html"))
          throw new DOMException("The parent cannot be used as a fragment context","HierarchyRequestError");

        // Template contents are a separate fragment. Parse in a template
        // and move the sanitized nodes into place without serializing them.
        const run = unsafe && !!options?.runScripts && !(context instanceof HTMLTemplateElement);
        if (!template && !run) return native.call(this,markup,options);
        const staging = context.cloneNode(false);
        append[+unsafe].call(staging,markup,options);
        const content = template ? staging.content : staging;
        const doc = parent.ownerDocument;
        const fragment = doc.createDocumentFragment();
        while (content.firstChild) fragment.appendChild(content.firstChild);
        if (run) {
          // Fresh scripts go through the normal connection, CSP and
          // script-type checks. Never activate scripts in template contents.
          for (const script of fragment.querySelectorAll("script")) {
            if (script.namespaceURI !== html) continue;
            const fresh = doc.createElement("script");
            for (const attr of script.attributes) fresh.setAttributeNS(attr.namespaceURI,attr.name,attr.value);
            while (script.firstChild) fresh.appendChild(script.firstChild);
            script.replaceWith(fresh);
          }
        }
        this[position](fragment);
      }
    };
    Object.defineProperty(proto,key,{value:methods[key],writable:true,enumerable:true,configurable:true});
  }
  // Buffer until close so tokenizer state (including split character
  // references and raw-text end tags) survives arbitrary chunk boundaries.
  // The existing sink performs context parsing, policy checks and sanitizing.
  const Stream = WritableStream;
  function installStream(proto,position,unsafe) {
    const suffix = unsafe ? "HTMLUnsafe" : "HTML";
    const name = "stream" + (position === "set" ? "" : position[0].toUpperCase()+position.slice(1)) + suffix;
    const sink = proto[position+suffix];
    const methods = {
      [name](options = undefined) {
        if (!proto.isPrototypeOf(this)) throw new TypeError("Illegal invocation");
        const target = this, chunks = [];
        return new Stream({
          write(chunk) {
            if (typeof chunk === "symbol") throw new TypeError("Invalid HTML chunk");
            chunks.push(String(chunk));
          },
          close() { sink.call(target,chunks.join(""),options); },
          abort() { chunks.length = 0; }
        });
      }
    };
    Object.defineProperty(proto,name,{value:methods[name],writable:true,enumerable:true,configurable:true});
  }
  for (const unsafe of [false,true]) {
    for (const pos of ["set","append","prepend"]) for (const proto of [element,ShadowRoot.prototype]) {
      if (pos !== "set") install(proto,pos,unsafe);
      installStream(proto,pos,unsafe);
    }
    for (const pos of ["before","after","replaceWith"]) for (const proto of [element,CharacterData.prototype]) {
      install(proto,pos,unsafe);
      installStream(proto,pos,unsafe);
    }
  }
})
