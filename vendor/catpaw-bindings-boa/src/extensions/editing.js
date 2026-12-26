(proto) => {
  "use strict";
  const design = new WeakSet(), busy = new WeakSet();
  const tags = {bold:"b", italic:"i", underline:"u", strikeThrough:"s", subscript:"sub", superscript:"sup"};
  const format = new Map(Object.entries(tags).map(([k,v])=>[k.toLowerCase(),v]));
  const commands = new Set([...format.keys(),"selectall","inserttext","insertlinebreak",
    "insertparagraph","insertimage","inserthtml","createlink","unlink","delete","forwarddelete"]);
  function host(doc, selection) {
    const active=doc.activeElement;
    if (active && /^(TEXTAREA|INPUT)$/.test(active.tagName) && !active.disabled &&
        !active.readOnly && typeof active.selectionStart === "number") return active;
    let node=selection?.focusNode;
    if (node?.nodeType !== 1) node=node?.parentElement;
    for (let el=node || active; el; el=el.parentElement) {
      const attr=el.getAttribute("contenteditable")?.toLowerCase();
      if (attr==="false") return null;
      if (attr==="" || attr==="true" || attr==="plaintext-only") return el;
    }
    return design.has(doc) ? doc.body : null;
  }
  function emit(el, type, text) {
    const opts={bubbles:true,composed:true,inputType:type,data:text};
    el.dispatchEvent(typeof InputEvent==="function" ? new InputEvent("input",opts) : new Event("input",opts));
  }
  function enabled(doc,key) {
    if (!commands.has(key)) return false;
    const s=doc.getSelection();
    if (!s) return false;
    if (key==="selectall") return true;
    const el=host(doc,s);
    if (!el) return false;
    return !/^(INPUT|TEXTAREA)$/.test(el.tagName) ||
           ["inserttext","delete","forwarddelete"].includes(key);
  }
  function apply(doc,key,value) {
    const selection=doc.getSelection(), el=host(doc,selection);
    if (el && /^(INPUT|TEXTAREA)$/.test(el.tagName)) {
      if (key==="selectall") { el.select(); return true; }
      let start=el.selectionStart,end=el.selectionEnd;
      if (key!=="inserttext") {
        if (start===end) {
          if (key==="delete") start=Math.max(0,start-1);
          else end=Math.min(el.value.length,end+1);
        }
        value="";
      }
      el.setRangeText(value,start,end,"end");
      emit(el,key==="inserttext"?"insertText":key==="delete"?"deleteContentBackward":"deleteContentForward",value);
      return true;
    }
    if (key==="selectall") {
      const root=el||doc.body||doc.documentElement;
      if (!root) return false;
      selection.selectAllChildren(root);
      return true;
    }
    if (!selection.rangeCount) selection.collapse(el,el.childNodes.length);
    let r=selection.getRangeAt(0);
    if (key==="delete" || key==="forwarddelete") {
      if (r.collapsed) selection.modify("extend",key==="delete"?"backward":"forward","character");
      selection.deleteFromDocument();
      emit(el,key==="delete"?"deleteContentBackward":"deleteContentForward",null);
      return true;
    }
    if (key==="unlink") {
      let node=r.commonAncestorContainer;
      if (node.nodeType!==1) node=node.parentElement;
      const a=node?.closest("a");
      if (!a || !el.contains(a)) return false;
      a.replaceWith(...a.childNodes);
      emit(el,"formatRemove",null);
      return true;
    }
    let item, inputType, retain=false;
    if (format.has(key) || key==="createlink") {
      if (r.collapsed || (key==="createlink" && !value)) return false;
      item=doc.createElement(format.get(key)||"a");
      if (key==="createlink") item.setAttribute("href",value);
      item.appendChild(r.extractContents());
      retain=true;
      inputType=key==="createlink"?"insertLink":"format"+key[0].toUpperCase()+key.slice(1);
    } else {
      if (key==="insertimage") {
        if (!value) return false;
        item=doc.createElement("img");
        item.setAttribute("src",value);
        inputType="insertImage";
      } else if (key==="inserthtml") {
        item=r.createContextualFragment(value);
        inputType="insertHTML";
      } else if (key==="insertlinebreak" || key==="insertparagraph") {
        item=doc.createElement(key==="insertlinebreak"?"br":"p");
        if (key==="insertparagraph") item.appendChild(doc.createElement("br"));
        inputType=key==="insertparagraph"?"insertParagraph":"insertLineBreak";
      } else {
        item=doc.createTextNode(value);
        inputType="insertText";
      }
      r.deleteContents();
    }
    const last=item.nodeType===11 ? item.lastChild : item;
    r.insertNode(item);
    if (retain) r.selectNodeContents(item);
    else if (last) { r.setStartAfter(last); r.collapse(true); }
    selection.removeAllRanges(); selection.addRange(r);
    emit(el,inputType,key==="inserttext"?value:null);
    return true;
  }
  Object.defineProperty(proto,"designMode",{
    configurable:true,enumerable:true,
    get(){return design.has(this)?"on":"off"},
    set(v){v=String(v).toLowerCase();if(v==="on")design.add(this);else if(v==="off")design.delete(this)}
  });
  const methods={
    queryCommandSupported(command){return commands.has(String(command).toLowerCase())},
    queryCommandEnabled(command){return enabled(this,String(command).toLowerCase())},
    execCommand(command,showUI=false,value="") {
      const key=String(command).toLowerCase();
      if(busy.has(this)||!enabled(this,key))return false;
      busy.add(this);
      try {return apply(this,key,String(value));}
      finally {busy.delete(this);}
    }
  };
  Object.defineProperties(proto,Object.getOwnPropertyDescriptors(methods));
}
