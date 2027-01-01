(templateHost => {
  "use strict";
  // Element, ShadowRoot and CharacterData are private holders. Ordinary
  // insertion calls the native sinks directly and never initializes streams.
  const {startStream, streamFragment} = Element.prototype;
  const html = "http://www.w3.org/1999/xhtml";
  const svg = "http://www.w3.org/2000/svg";
  const hierarchy = () => {
    throw new DOMException("Invalid HTML stream insertion point", "HierarchyRequestError");
  };

  // Flush runs that return to the fragment's initial tokenizer and tree
  // builder states. Retain incomplete tokens (including split references,
  // surrogate pairs and CRLF) and context-sensitive markup for the parser.
  function completePrefix(text) {
    let pos = 0, end = 0;
    const stack = [];
    while (pos < text.length) {
      const next = text.indexOf("<", pos);
      if (next < 0) {
        if (stack.length) break;
        const partial = /(?:&(?:#[xX][0-9a-fA-F]*|#[0-9]*|[a-zA-Z0-9]*)?|\r|[\uD800-\uDBFF])$/.exec(text);
        return partial ? partial.index : text.length;
      }
      if (!stack.length) end = next;
      if (/^<[^a-zA-Z!/?]/.test(text.slice(next,next+2))) {
        pos = next + 1;
        continue;
      }
      // Only recognize a conservative, balanced subset here. Native HTML
      // parsing and filtering always process the actual markup.
      // A closed inline script with plain script data has no parser
      // state left to carry into the next chunk. Leave escaped script
      // data and external scripts to the full fragment parser.
      if (!stack.length && /^<script>/i.test(text.slice(next,next+8))) {
        const close = text.indexOf("<",next+8);
        if (close < 0 || !/^<\/script>$/i.test(text.slice(close,close+9))) break;
        end = pos = close+9;
        continue;
      }
      const tag = /^<(\/?)(div|span|p|i|b|em|strong|u|small|section|br|hr|img)(?:\s[^<>"']*)?>/i.exec(text.slice(next));
      if (!tag) break;
      const name = tag[2].toLowerCase();
      if (tag[1]) {
        if (stack.pop() !== name) break;
      } else if (name !== "br" && name !== "hr" && name !== "img") {
        stack.push(name);
      }
      pos = next + tag[0].length;
      if (!stack.length) end = pos;
    }
    return end;
  }

  function installStream(proto,position,unsafe) {
    const adjacent = position === "before" || position === "after" || position === "replaceWith";
    const suffix = unsafe ? "HTMLUnsafe" : "HTML";
    const name = "stream" + (position === "set" ? "" : position[0].toUpperCase()+position.slice(1)) + suffix;
    const iface = adjacent ? "Node" : proto === ShadowRoot.prototype ? "ShadowRoot" : "Element";
    const methods = {
      [name](options = undefined) {
        if (!proto.isPrototypeOf(this)) throw new TypeError("Illegal invocation");
        let context, parent, ref = null;
        const state = startStream(options, iface+" "+name, () => {
          parent = adjacent ? this.parentNode : this;
          if (!parent) hierarchy();
          if (parent instanceof ShadowRoot) context = parent.host;
          else if (parent.nodeType === 11) context = templateHost(parent);
          else context = parent;
          if (!context || context.nodeType !== 1 ||
              (adjacent && parent instanceof HTMLTemplateElement) ||
              (position !== "set" && context.namespaceURI === html && context.localName === "html"))
            hierarchy();
          if (context.localName === "script" && (context.namespaceURI === html || context.namespaceURI === svg))
            throw new DOMException("A script cannot be a stream context", "NotSupportedError");
          if (parent instanceof HTMLTemplateElement) parent = parent.content;
          if (position === "before") ref = this;
          else if (adjacent) ref = this.nextSibling;
          else if (position === "prepend") ref = parent.firstChild;
        }, this);
        if (position === "set") parent.replaceChildren();
        if (position === "replaceWith") this.remove();
        const normal = context.namespaceURI === html &&
          /^(div|span|body|article|section|main|aside|p|header|footer|nav)$/.test(context.localName);
        let pending = "";
        function flush(length) {
          if (!length) return;
          const fragment = streamFragment(context,pending.slice(0,length),state,parent);
          pending = pending.slice(length);
          // The reference is captured once. Never follow a moved node into
          // another tree, including when a previous insertion ran script.
          const nodes = Array.from(fragment.childNodes);
          let index = 0;
          function insert() {
            while (index < nodes.length) {
              const node = nodes[index++];
              if (node.parentNode !== fragment) continue;
              if (ref && ref.parentNode !== parent) hierarchy();
              const previous = ref ? ref.previousSibling : parent.lastChild;
              if (node.nodeType === 3 && previous?.nodeType === 3) {
                fragment.removeChild(node);
                previous.appendData(node.data);
                continue;
              }
              // A classic external script blocks subsequent parser insertions.
              // Observe completion before inserting, including a cached load.
              if (state.runScripts && node instanceof HTMLScriptElement &&
                  parent.isConnected && node.hasAttribute("src") &&
                  !node.hasAttribute("async") && !node.hasAttribute("defer") &&
                  !node.hasAttribute("nomodule") && !node.hasAttribute("for") &&
                  /^(?:(?:application|text)\/(?:x-)?(?:java|ecma)script)?$/i.test(node.type.trim())) {
                const ready = new Promise(resolve=>{
                  function finish() {
                    node.removeEventListener("load",finish);
                    node.removeEventListener("error",finish);
                    resolve();
                  }
                  node.addEventListener("load",finish);
                  node.addEventListener("error",finish);
                });
                parent.insertBefore(node,ref);
                return ready.then(insert);
              }
              parent.insertBefore(node,ref);
            }
          }
          return insert();
        }
        return new WritableStream({
          write(chunk) {
            if (typeof chunk === "symbol") throw new TypeError("Invalid HTML chunk");
            pending += String(chunk);
            if (normal) return flush(completePrefix(pending));
          },
          close() { return flush(pending.length); },
          abort() { pending = ""; }
        });
      }
    };
    Object.defineProperty(proto,name,{value:methods[name],writable:true,enumerable:true,configurable:true});
  }
  for (const unsafe of [false,true]) {
    for (const pos of ["set","append","prepend"]) for (const proto of [Element.prototype,ShadowRoot.prototype])
      installStream(proto,pos,unsafe);
    for (const pos of ["before","after","replaceWith"]) for (const proto of [Element.prototype,CharacterData.prototype])
      installStream(proto,pos,unsafe);
  }
})
