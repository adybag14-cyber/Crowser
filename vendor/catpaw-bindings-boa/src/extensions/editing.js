(WeakSet, String, WeakMap) => {
  "use strict";
  const design = new WeakSet(), busy = new WeakSet(), settings = new WeakMap();
  const marks = {__proto__:null, bold:"b",italic:"i",underline:"u",strikethrough:"strike",
    subscript:"sub",superscript:"sup"};
  const values = {__proto__:null,forecolor:"color",hilitecolor:"backgroundColor",
    backcolor:"backgroundColor",fontname:"fontFamily",fontsize:"fontSize"};
  const alignment = {__proto__:null,justifyleft:"left",justifyright:"right",justifycenter:"center",justifyfull:"justify"};
  const lists = {__proto__:null,insertorderedlist:"ol",insertunorderedlist:"ul"};
  const modes = {__proto__:null,stylewithcss:true,usecss:true,defaultparagraphseparator:true};
  const history = new WeakMap();
  const controlCommands = {__proto__:null,cut:true,copy:true,paste:true,undo:true,redo:true};
  const commands = {__proto__:null,...controlCommands,...marks,...values,...alignment,...lists,...modes,
    selectall:true,inserttext:true,insertlinebreak:true,insertparagraph:true,insertimage:true,
    inserthorizontalrule:true,inserthtml:true,createlink:true,unlink:true,delete:true,forwarddelete:true,
    indent:true,outdent:true,formatblock:true,removeformat:true};
  const blocks = /^(address|article|aside|blockquote|dd|div|dt|footer|h[1-6]|header|hgroup|nav|p|pre|section)$/;
  const containers = /^(address|blockquote|dd|div|dt|h[1-6]|p|pre|li|td|th|section|article)$/;
  const inlineTags = /^(a|abbr|acronym|b|bdi|bdo|big|cite|code|dfn|em|font|i|kbd|mark|nobr|s|samp|small|span|strike|strong|sub|sup|tt|u|var)$/;
  const sizes = ["","x-small","small","medium","large","x-large","xx-large","xxx-large"];

  function config(doc) {
    let result=settings.get(doc);
    if (!result) {
      result={css:false,paragraph:"div",pending:null};
      settings.set(doc,result);
    }
    return result;
  }
  function keyOf(command){
    if(typeof command==="symbol")throw new TypeError("Expected an editing command");
    return String(command).toLowerCase();
  }
  function element(node){return node?.nodeType===1?node:node?.parentElement}
  function editorFor(doc,node) {
    let editable=null;
    for(let el=element(node);el;el=el.parentElement){
      // A form control is atomic in the surrounding editor. In particular
      // a programmatic Range endpoint inside an option must not edit it.
      if(el.localName==="select")return null;
      const attr=el.getAttribute("contenteditable")?.toLowerCase();
      if(attr==="false")return editable;
      if(attr===""||attr==="true"||attr==="plaintext-only")editable=el;
    }
    return editable || (design.has(doc)?doc.body:null);
  }
  function host(doc,s) {
    const active=doc.activeElement;
    if (active && /^(TEXTAREA|INPUT)$/.test(active.tagName) && !active.disabled &&
        !active.readOnly && typeof active.selectionStart === "number") return active;
    const root=editorFor(doc,s?.focusNode||active);
    if(s?.anchorNode&&editorFor(doc,s.anchorNode)!==root)return null;
    return root;
  }
  function formatInputType(key){
    switch(key){
      case "createlink":return "insertLink";
      case "unlink":return "";
      case "removeformat":return "formatRemove";
      case "strikethrough":return "formatStrikeThrough";
      case "insertorderedlist":return "insertOrderedList";
      case "insertunorderedlist":return "insertUnorderedList";
    }
    if(alignment[key])return "formatJustify"+key[7].toUpperCase()+key.slice(8);
    return "format"+key[0].toUpperCase()+key.slice(1);
  }
  function emit(el,type,text=null) {
    const opts={bubbles:true,composed:true,inputType:type,data:text};
    el.dispatchEvent(typeof InputEvent==="function" ? new InputEvent("input",opts) : new Event("input",opts));
  }
  function enabled(doc,key) {
    if(!commands[key]) return false;
    if(modes[key]){
      const el=doc.activeElement;
      return !/^(INPUT|TEXTAREA)$/.test(el?.tagName)||!!editorFor(doc,el.parentNode);
    }
    const s=doc.getSelection();
    if(!s)return false;
    if(key==="selectall")return true;
    const el=host(doc,s);
    if(!el)return false;
    if(/^(INPUT|TEXTAREA)$/.test(el.tagName)){
      if(key==="undo"||key==="redo"){
        const h=history.get(el);
        if(!h||el.value!==h.value){history.delete(el);return false;}
        return !!h[key].length;
      }
      if(key==="copy"||key==="cut")return el.selectionStart!==el.selectionEnd&&el.type!=="password";
      if(key==="paste")return config(doc).clipboard!==undefined;
      if(key==="insertlinebreak"||key==="insertparagraph")return el.tagName==="TEXTAREA";
      return ["inserttext","inserthtml","delete","forwarddelete"].includes(key);
    }
    if(controlCommands[key])return false;
    if(el.getAttribute("contenteditable")?.toLowerCase()==="plaintext-only")
      return ["inserttext","inserthtml","insertlinebreak","insertparagraph","delete","forwarddelete"].includes(key);
    return true;
  }
  function current(doc,s,create=false){
    const state=config(doc);
    let pending=state.pending;
    if(pending && (!s?.isCollapsed || pending.node!==s.focusNode || pending.offset!==s.focusOffset)){
      state.pending=pending=null;
    }
    if(!pending && create){
      state.pending=pending={node:s.focusNode,offset:s.focusOffset,styles:{__proto__:null}};
    }
    return pending?.styles;
  }
  function blockOf(node,root) {
    for(let el=element(node);el&&el!==root;el=el.parentElement)
      if(containers.test(el.localName))return el;
    return null;
  }
  function listOf(node,root){
    for(let el=element(node);el&&el!==root;el=el.parentElement)
      if(el.localName==="ol"||el.localName==="ul")return el;
    return null;
  }
  function nodesIn(range,root) {
    // Take a snapshot before splitting text. Live ranges can move during
    // mutation, especially when both endpoints are in the same text node.
    const runs=[];
    if(!range||range.collapsed)return runs;
    const start=range.startContainer,end=range.endContainer;
    const common=range.commonAncestorContainer;
    let n=common;
    while(n){
      const selected=n===common||range.intersectsNode(n);
      const exclude=n.nodeType===1 && n!==root &&
        (n.getAttribute("contenteditable")?.toLowerCase()==="false" || /^(script|style|template)$/.test(n.localName));
      if(selected&&!exclude){
        if(n.nodeType===3){
          const from=n===start?range.startOffset:0,to=n===end?range.endOffset:n.length;
          // Collapsed whitespace between two block boxes is not a
          // formattable run. Wrapping it creates a visible anonymous line.
          const gap=/^[\t\n\r ]+$/.test(n.data)&&containers.test(n.previousSibling?.localName)&&
            containers.test(n.nextSibling?.localName)&&!preservesLines(n);
          if(from<to&&!gap)runs.push({node:n,from,to});
        }else if(n.nodeType===1&&/^(img|br)$/.test(n.localName)){
          runs.push({node:n,from:0,to:1});
        }else if(n.firstChild){
          n=n.firstChild;
          continue;
        }
      }
      while(n!==common&&!n.nextSibling)n=n.parentNode;
      if(!n||n===common)break;
      n=n.nextSibling;
    }
    return runs;
  }
  function style(el){
    return el.ownerDocument.defaultView?.getComputedStyle(el)||el.style;
  }
  function legacySize(value){
    const keyword=sizes.indexOf(value);
    if(keyword>0)return String(keyword);
    const pixel=parseFloat(value);
    if(!Number.isFinite(pixel))return "3";
    const limits=[11.5,14.5,17,21,28,40];
    for(let i=0;i<limits.length;i++)if(pixel<limits[i])return String(i+1);
    return "7";
  }
  function effective(el,key,root) {
    if(!el)return "";
    if(lists[key])return listOf(el,root)?.localName===lists[key];
    if(key==="formatblock"){
      for(let at=el;at&&at!==root;at=at.parentElement){
        if(blocks.test(at.localName))return at.localName;
        if(containers.test(at.localName))break;
      }
      return "";
    }
    if(alignment[key]){
      const st=style(blockOf(el,root)||el);
      const align=st.textAlign;
      if(align==="start"||!align||align==="end"){
        return (align==="end")!==(st.direction==="rtl")?"right":"left";
      }
      return align;
    }
    if(key==="bold"){
      const weight=style(el).fontWeight;
      return weight==="bold"||weight==="bolder"||Number(weight)>=600;
    }
    if(key==="italic")return /^(italic|oblique)/.test(style(el).fontStyle);
    if(key==="forecolor")return style(el).color;
    if(key==="fontname")return style(el).fontFamily.replace(/^(['"])(.+)\1$/,"$2");
    if(key==="fontsize")return legacySize(style(el).fontSize);
    for(let n=el;n;n=n.parentElement){
      const st=style(n);
      if(key==="subscript"||key==="superscript"){
        if(st.verticalAlign==="sub"||st.verticalAlign==="super")return st.verticalAlign===(key==="subscript"?"sub":"super");
        if(n.localName==="sub"||n.localName==="sup")return n.localName===marks[key];
      }else if(key==="underline"||key==="strikethrough"){
        if((st.textDecorationLine||st.textDecoration||"").split(/\s+/).includes(key==="underline"?"underline":"line-through"))return true;
      }else if(key==="hilitecolor"||key==="backcolor"){
        const color=st.backgroundColor;
        if(color&&color!=="transparent"&&!/^rgba\([^)]*,\s*0\)$/.test(color))return color;
      }
      if(n===root)break;
    }
    return values[key]?"rgba(0, 0, 0, 0)":false;
  }
  function query(doc,key,kind){
    const empty=kind==="value"?"":false;
    if(key==="defaultparagraphseparator"&&kind==="value")return config(doc).paragraph;
    if(key==="stylewithcss"&&kind==="state")return config(doc).css;
    if(!marks[key]&&!values[key]&&!alignment[key]&&!lists[key]&&key!=="formatblock")return empty;
    if(kind==="value"&&(marks[key]||lists[key]))return empty;
    if(kind==="state"&&(values[key]||key==="formatblock"))return empty;
    const s=doc.getSelection();
    if(!s?.rangeCount)return empty;
    const overrides=current(doc,s);
    if(kind!=="indeterm"&&overrides&&key in overrides)return overrides[key];
    const r=s.getRangeAt(0),root=host(doc,s);
    if(key==="formatblock"&&kind==="value"&&r.commonAncestorContainer.localName==="dl"&&
       /^(dt|dd)$/.test(blockOf(r.startContainer,root)?.localName)&&
       /^(dt|dd)$/.test(blockOf(r.endContainer,root)?.localName))return "dl";
    const runs=nodesIn(r,root);
    let saw=false,first,previous;
    for(let i=0;i<runs.length||i===0;i++){
      const el=element(runs[i]?.node||r.startContainer);
      if(!el||el===previous)continue;
      previous=el;
      let v=effective(el,key,root);
      if(kind==="value"){
        if(key!=="formatblock")return v;
        if(saw&&v!==first)return "";
      }
      if(alignment[key])v=v===alignment[key];
      if(kind==="state"&&!v)return false;
      if(kind==="indeterm"&&saw&&first!==v)return true;
      first=v;
      saw=true;
    }
    if(kind==="value")return first||"";
    return kind==="state"&&saw;
  }
  function normalize(doc,key,value){
    if(key==="fontsize"){
      const m=/^\s*([+-]?)([0-9]+)/.exec(value);
      if(!m)return null;
      const n=Number(m[2]);
      return String(Math.max(1,Math.min(7,m[1]==="+"?3+n:m[1]==="-"?3-n:n)));
    }
    if(key==="forecolor"||key==="backcolor"||key==="hilitecolor"){
      const span=doc.createElement("span");
      span.style.color=value;
      if(!span.style.color&&/^[a-f0-9]{3}(?:[a-f0-9]{3})?$/i.test(value))span.style.color="#"+value;
      return span.style.color||null;
    }
    if((key==="fontname"||key==="createlink")&&!value)return null;
    return value;
  }
  function unwrap(el){
    const parent=el.parentNode;
    while(el.firstChild)parent.insertBefore(el.firstChild,el);
    el.remove();
  }
  function wrap(doc,node,tag){
    const el=doc.createElement(tag);
    node.parentNode.insertBefore(el,node);
    el.appendChild(node);
    return el;
  }
  function splitAt(node,ancestor){
    // Separate the selected branch from its siblings at every inline
    // level, preserving both unselected sides of a partial toggle.
    for(let at=node;at?.parentNode;){
      const parent=at.parentNode;
      if(at.previousSibling){
        const left=parent.cloneNode(false);
        left.removeAttribute("id");
        parent.before(left);
        while(at.previousSibling)left.appendChild(parent.firstChild);
      }
      if(at.nextSibling){
        const right=parent.cloneNode(false);
        right.removeAttribute("id");
        parent.after(right);
        while(at.nextSibling)right.appendChild(at.nextSibling);
      }
      if(parent===ancestor)break;
      at=parent;
    }
  }
  function clearMark(node,key,root){
    for(let at=node.parentElement;at&&at!==root&&inlineTags.test(at.localName);){
      const parent=at.parentElement, name=at.localName;
      const remove=(key==="removeformat"&&name!=="a")||(key==="unlink"&&name==="a")||
        name===marks[key]||(key==="bold"&&name==="strong")||(key==="italic"&&name==="em")||
        (key==="strikethrough"&&name==="s");
      let attr;
      if(key==="bold")attr="font-weight";
      if(key==="italic")attr="font-style";
      if(key==="underline"||key==="strikethrough")attr="text-decoration";
      if(key==="superscript"||key==="subscript")attr="vertical-align";
      if(key==="forecolor")attr="color";
      if(key==="fontname")attr="font-family";
      if(key==="fontsize")attr="font-size";
      const legacy=key==="forecolor"?"color":key==="fontname"?"face":key==="fontsize"?"size":null;
      const font=name==="font"&&legacy&&at.hasAttribute(legacy);
      const styled=attr&&at.style.getPropertyValue(attr);
      if(remove||styled||font){
        splitAt(node,at);
        if(remove)unwrap(at);
        else {
          if(font)at.removeAttribute(legacy);
          if(styled)at.style.removeProperty(attr);
          if(!at.style.cssText)at.removeAttribute("style");
          if((name==="span"||name==="font")&&!at.attributes.length)unwrap(at);
        }
      }
      // Do not split a second formatting context higher in the tree.
      if(values[key]&&(styled||font||at.id||at.className))break;
      at=parent;
    }
  }
  function mark(doc,node,key,value,root){
    if(key==="removeformat"||key==="unlink"||value===false){
      clearMark(node,key,root);
      if(value!==false || !effective(element(node),key,root))return;
      const span=wrap(doc,node,"span");
      if(key==="bold")span.style.fontWeight="normal";
      else if(key==="italic")span.style.fontStyle="normal";
      else if(key==="subscript"||key==="superscript")span.style.verticalAlign="baseline";
      else span.style.textDecoration="none";
      return;
    }
    if(key==="createlink"){
      clearMark(node,"unlink",root);
      wrap(doc,node,"a").setAttribute("href",value);
      return;
    }
    if(marks[key]&&effective(element(node),key,root))return;
    if(key==="forecolor"||key==="fontname"||key==="fontsize")clearMark(node,key,root);
    if(key==="subscript"||key==="superscript")
      clearMark(node,key==="subscript"?"superscript":"subscript",root);
    const css=config(doc).css;
    if(key==="forecolor"&&node.parentElement!==root&&
       node.parentElement?.style.color&&effective(node.parentElement,key,root)===value)return;
    if(!css&&marks[key]){
      wrap(doc,node,marks[key]);
      return;
    }
    if(!css&&["forecolor","fontname","fontsize"].includes(key)){
      if(key==="forecolor"){
        const rgb=/^rgb\((\d+), (\d+), (\d+)\)$/.exec(value);
        if(rgb)value="#"+rgb.slice(1).map(v=>Number(v).toString(16).padStart(2,"0")).join("");
      }
      wrap(doc,node,"font").setAttribute(key==="fontname"?"face":key==="fontsize"?"size":"color",value);
      return;
    }
    const span=wrap(doc,node,"span");
    if(key==="bold")span.style.fontWeight="bold";
    else if(key==="italic")span.style.fontStyle="italic";
    else if(key==="underline"||key==="strikethrough")span.style.textDecoration=key==="underline"?"underline":"line-through";
    else if(key==="superscript"||key==="subscript")span.style.verticalAlign=key==="superscript"?"super":"sub";
    else span.style[values[key]]=key==="fontsize"?sizes[Number(value)]:value;
  }
  function format(doc,key,value,s,r,root){
    value=normalize(doc,key,value);
    if(value===null)return false;
    if(marks[key])value=!query(doc,key,"state");
    if(r.collapsed){
      const overrides=current(doc,s,true);
      if(key==="removeformat")config(doc).pending=null;
      else if(key==="unlink")delete overrides.createlink;
      else {
        if(key==="subscript")delete overrides.superscript;
        if(key==="superscript")delete overrides.subscript;
        overrides[key]=value;
      }
      return true;
    }
    const backwards=s.anchorNode===r.endContainer&&s.anchorOffset===r.endOffset;
    const runs=nodesIn(r,root);
    if(!runs.length)return true;
    for(const run of runs){
      let node=run.node;
      if(node.nodeType===3){
        if(run.to<node.length)node.splitText(run.to);
        if(run.from>0)run.node=node=node.splitText(run.from);
      }
      mark(doc,node,key,value,root);
    }
    const first=runs[0].node,last=runs[runs.length-1].node;
    const after=doc.createRange();
    if(first.nodeType===3)after.setStart(first,0);else after.setStartBefore(first);
    if(last.nodeType===3)after.setEnd(last,last.length);else after.setEndAfter(last);
    if(backwards)s.setBaseAndExtent(after.endContainer,after.endOffset,after.startContainer,after.startOffset);
    else {s.removeAllRanges();s.addRange(after)}
    emit(root,formatInputType(key),key==="createlink"?value:null);
    return true;
  }
  function separatesLines(node){
    return containers.test(node?.localName)||/^(ul|ol|dl|table|hr)$/.test(node?.localName);
  }
  function collectBlock(doc,node,root,tag,oneLine){
    let item=node;
    while(item&&item!==root&&item.parentNode!==root)item=item.parentNode;
    const block=doc.createElement(tag);
    if(!item||item===root){root.appendChild(block);block.appendChild(doc.createElement("br"));return block}
    const isInline=n=>n&&!separatesLines(n)&&(!oneLine||n.localName!=="br");
    while(isInline(item.previousSibling))item=item.previousSibling;
    root.insertBefore(block,item);
    if(oneLine&&block.previousSibling?.localName==="br")block.previousSibling.remove();
    while(isInline(item)){const next=item.nextSibling;block.appendChild(item);item=next}
    if(oneLine&&item?.localName==="br")item.remove();
    return block;
  }
  function rename(doc,node,tag){
    if(node.localName===tag)return node;
    const out=doc.createElement(tag);
    for(const a of Array.from(node.attributes))out.setAttribute(a.name,a.value);
    node.parentNode.insertBefore(out,node);
    while(node.firstChild)out.appendChild(node.firstChild);
    node.remove();
    return out;
  }
  function blockAction(doc,key,value,s,r,root){
    if(key==="formatblock"){
      value=value.toLowerCase().replace(/^<([^<>]+)>$/,"$1");
      if(!blocks.test(value))return false;
    }
    const start=r.startContainer,so=r.startOffset,end=r.endContainer,eo=r.endOffset;
    const runs=nodesIn(r,root);
    let caret=start;
    if(r.collapsed&&start===root){
      const right=root.childNodes[so],left=so?root.childNodes[so-1]:null;
      if(right&&!containers.test(right.localName))caret=right;
      else if(left&&!containers.test(left.localName))caret=left;
    }
    const points=runs.length?runs.map(run=>run.node):[caret];
    const selected=[],generated=new Set();
    for(const point of points){
      if(!root.contains(point))continue;
      let block=blockOf(point,root);
      if(!block){
        if(key==="outdent")continue;
        if(alignment[key]&&effective(element(point),key,root)===alignment[key])continue;
        block=collectBlock(doc,point,root,config(doc).paragraph,!!lists[key]);
        generated.add(block);
      }
      if(!selected.includes(block))selected.push(block);
    }
    let previousList=null,previousQuote=null;
    const turnOff=lists[key]&&selected.every(node=>node.localName==="li"&&
      listOf(node,root)?.localName===lists[key]);
    for(let block of selected){
      if(!root.contains(block))continue;
      if(lists[key]){
        const list=listOf(block,root);
        if(list&&turnOff){
          splitAt(block,list);
          unwrap(list);
          rename(doc,block,config(doc).paragraph);
        }else if(list){
          if(block.localName==="li"&&list.localName!==lists[key])splitAt(block,list);
          const converted=rename(doc,list,lists[key]);
          if(previousList&&previousList.nextSibling===converted){
            while(converted.firstChild)previousList.appendChild(converted.firstChild);
            converted.remove();
          }else previousList=converted;
        }else{
          if(!previousList||previousList.nextSibling!==block){
            previousList=doc.createElement(lists[key]);
            block.parentNode.insertBefore(previousList,block);
          }
          previousList.appendChild(rename(doc,block,"li"));
        }
      }else if(key==="formatblock"){
        if(block.localName==="li"||block.localName==="td"||block.localName==="th"){
          const inner=doc.createElement(value);
          while(block.firstChild)inner.appendChild(block.firstChild);
          block.appendChild(inner);
        }else rename(doc,block,value);
      }else if(key==="indent"){
        if(previousQuote&&previousQuote.nextSibling===block)previousQuote.appendChild(block);
        else previousQuote=wrap(doc,block,"blockquote");
        if(generated.has(block))unwrap(block);
      }else if(key==="outdent"){
        const quote=block.closest("blockquote");
        if(quote&&quote!==root&&root.contains(quote)){
          if(quote!==block&&Array.from(quote.childNodes).some(node=>
              !node.contains(block)&&(node.nodeType===1||node.textContent.trim())))splitAt(block,quote);
          unwrap(quote);
        }
        else block.style.removeProperty("margin-inline-start");
      }else if(alignment[key]){
        block.removeAttribute("align");
        block.style.textAlign=alignment[key];
      }
    }
    if(root.contains(start)&&root.contains(end)&&start.nodeType===3&&end.nodeType===3)
      s.setBaseAndExtent(start,so,end,eo);
    else if(caret!==start&&root.contains(caret))
      s.collapse(caret.parentNode,Array.prototype.indexOf.call(caret.parentNode.childNodes,caret));
    emit(root,formatInputType(key));
    return true;
  }
  function preservesLines(node){
    return /^(pre|pre-wrap|pre-line|break-spaces)$/.test(style(element(node)).whiteSpace);
  }
  function keepTypingStyle(doc,s,pending){
    if(pending)config(doc).pending={node:s.focusNode,offset:s.focusOffset,styles:pending};
  }
  function lineBreak(doc,r,s,root){
    const pending=current(doc,s);
    r.deleteContents();
    const parent=element(r.startContainer);
    const newline=preservesLines(parent);
    const br=()=>doc.createElement("br");
    const item=newline?doc.createTextNode("\n"):br();
    r.insertNode(item);
    // A terminal break needs a second, invisible line box for the caret.
    const block=blockOf(parent,root)||root;
    let end=true;
    for(let n=item;n!==block&&n;n=n.parentNode){
      for(let next=n.nextSibling;next;next=next.nextSibling){
        if(next.nodeType===1||next.data?.length){end=false;break;}
      }
      if(!end)break;
    }
    if(end)item.after(br());
    r.setStartAfter(item);
    s.collapse(r.startContainer,r.startOffset);
    keepTypingStyle(doc,s,pending);
    emit(root,"insertLineBreak");
    return true;
  }
  function paragraph(doc,r,s,root){
    const pending=current(doc,s);
    // An editing host cannot itself be split. Phrasing content stays
    // phrasing even when the host generates a block-level CSS box.
    const phrasing=inlineTags.test(root.localName)||/^(p|h[1-6]|pre)$/.test(root.localName);
    let block=blockOf(r.startContainer,root);
    if(phrasing){
      block=null;
      for(let el=element(r.startContainer);el&&el!==root;el=el.parentElement){
        if(/^(block|list-item|flow-root)$/.test(style(el).display)){
          block=el;
          break;
        }
      }
    }
    const split=block&&(phrasing||/^(p|div|li|dd|dt|h[1-6])$/.test(block.localName));
    if(!split&&(phrasing||style(root).display.startsWith("inline")))return lineBreak(doc,r,s,root);
    r.deleteContents();
    const source=block||root;
    const tail=doc.createRange();
    tail.setStart(r.startContainer,r.startOffset);
    tail.setEnd(source,source.childNodes.length);
    const tag=config(doc).paragraph;
    const next=split?source.cloneNode(false):doc.createElement(tag);
    next.removeAttribute("id");
    // extractContents clones every partially selected ancestor. Keep IDs
    // on the existing elements, including IDs of wholly moved descendants.
    const splitIds=new Set();
    for(let n=element(r.startContainer);n&&n!==source;n=n.parentElement)
      if(n.id)splitIds.add(n.id);
    next.appendChild(tail.extractContents());
    // Whitespace collapsed against a paragraph edge cannot provide a
    // caret position. Keep preserved spaces and non-breaking spaces.
    if(/^(normal|nowrap)$/.test(style(source).whiteSpace)){
      for(const part of [source,next]){
        const only=part.firstChild;
        if(only?.nodeType===3&&!only.nextSibling&&/^[ \t\r\n]+$/.test(only.data))only.remove();
      }
    }
    if(splitIds.size)for(const n of next.querySelectorAll("[id]"))
      if(splitIds.has(n.id))n.removeAttribute("id");
    const empty=node=>!node.textContent&&!node.querySelector("br,img");
    let caret=next;
    while(caret.firstElementChild&&inlineTags.test(caret.firstElementChild.localName))
      caret=caret.firstElementChild;
    if(empty(next)){
      caret.replaceChildren(doc.createElement("br"));
    }
    if(split){
      if(empty(block)){
        let first=block;
        while(first.firstElementChild&&inlineTags.test(first.firstElementChild.localName))
          first=first.firstElementChild;
        first.appendChild(doc.createElement("br"));
      }
      block.after(next);
      if(style(block).display.startsWith("inline")){
        wrap(doc,block,"div");
        wrap(doc,next,"div");
      }
    }else{
      if(empty(source)){
        const first=doc.createElement(tag);first.appendChild(doc.createElement("br"));source.appendChild(first);
      }
      source.appendChild(next);
    }
    s.collapse(caret,0);
    keepTypingStyle(doc,s,pending);
    emit(root,"insertParagraph");
    return true;
  }
  // Text controls have a selection and undo history independent of the
  // document range. A programmatic value change invalidates the history.
  function editControl(doc,el,key,value){
    if(key==="selectall"){el.select();return true;}
    let start=el.selectionStart,end=el.selectionEnd;
    const before={value:el.value,start,end,direction:el.selectionDirection};
    let h=history.get(el);
    if(!h||h.value!==before.value){
      h={undo:[],redo:[],value:before.value};
      history.set(el,h);
    }
    if(key==="undo"||key==="redo"){
      const snapshot=h[key].pop();
      h[key==="undo"?"redo":"undo"].push(before);
      el.value=h.value=snapshot.value;
      history.set(el,h);
      el.setSelectionRange(snapshot.start,snapshot.end,snapshot.direction);
      emit(el,key==="undo"?"historyUndo":"historyRedo");
      return true;
    }
    let input="insertText";
    if(key==="copy"||key==="cut"){
      // A document-local buffer never reads or writes the host clipboard.
      config(doc).clipboard=before.value.slice(start,end);
      if(key==="copy")return true;
      input="deleteByCut";
      value="";
    }else if(key==="paste"){
      input="insertFromPaste";
      value=config(doc).clipboard;
    }else if(key==="inserthtml"){
      const template=doc.createElement("template");
      template.innerHTML=value;
      value=template.content.textContent;
    }else if(key==="insertlinebreak"||key==="insertparagraph"){
      input=key==="insertlinebreak"?"insertLineBreak":"insertParagraph";
      value="\n";
    }else if(key==="delete"||key==="forwarddelete"){
      input=key==="delete"?"deleteContentBackward":"deleteContentForward";
      if(start===end){
        if(key==="delete"){
          start=Math.max(0,start-1);
          if(start&&before.value.codePointAt(start-1)>65535)start--;
        }else end=Math.min(before.value.length,end+(before.value.codePointAt(end)>65535?2:1));
      }
      value="";
    }
    el.setRangeText(value,start,end,"end");
    if(el.value!==before.value){
      history.set(el,h);
      h.undo.push(before);
      if(h.undo.length>100)h.undo.shift();
      h.redo.length=0;
      h.value=el.value;
    }
    emit(el,input,input==="insertText"||input==="insertFromPaste"?value:null);
    return true;
  }

  // Keep the run at the deletion point visible under CSS space collapsing.
  // Interior ordinary spaces allow line breaks. Line edges need a NBSP.
  function rebalance(s,inserting=false,text=s.focusNode,offset=s.focusOffset){
    if(!s.isCollapsed||text?.nodeType!==3||!text.parentElement)return;
    const data=text.data;
    if(!data.length){
      if(inserting)return;
      const parent=text.parentNode,index=Array.prototype.indexOf.call(parent.childNodes,text);
      text.remove();
      s.collapse(parent,index);
      return;
    }
    let start=offset,end=offset;
    while(start&&(data[start-1]===" "||data[start-1]==="\u00a0"))start--;
    while(end<data.length&&(data[end]===" "||data[end]==="\u00a0"))end++;
    if(start===end)return;
    // A run that crosses a text or formatting boundary cannot be
    // normalized in isolation without changing the adjacent inline box.
    for(let node=text;!inserting&&node;node=node.parentElement){
      if((start===0&&node.previousSibling&&node.previousSibling.localName!=="br"&&!separatesLines(node.previousSibling))||
         (end===data.length&&node.nextSibling&&node.nextSibling.localName!=="br"&&!separatesLines(node.nextSibling)))return;
      if(node.parentElement===null||node.parentElement.hasAttribute("contenteditable")||
          containers.test(node.parentElement.localName))break;
    }
    const style=getComputedStyle(text.parentElement);
    if(["pre","pre-wrap","break-spaces"].includes(style.whiteSpace))return;
    const left=start===0&&(inserting||!text.previousSibling||text.previousSibling.localName==="br"||separatesLines(text.previousSibling));
    const right=end===data.length&&(inserting||!text.nextSibling||text.nextSibling.localName==="br"||separatesLines(text.nextSibling));
    let run="";
    for(let i=start;i<end;i++){
      const hard=(i===start&&left)||(i===end-1&&right)||(end-start>1&&(i-start)%2===0);
      run+=hard?"\u00a0":" ";
    }
    if(run!==data.slice(start,end)){
      const focus=s.focusNode,caret=s.focusOffset;
      text.replaceData(start,end-start,run);
      s.collapse(focus,caret);
    }
  }

  // Find the adjacent editable leaf without crossing an editing host, a
  // replaced element, or a hard break. Ignore formatting whitespace between
  // blocks, but retain significant whitespace inside a line.
  function neighbor(node,root,back){
    const side=back?"previousSibling":"nextSibling",child=back?"lastChild":"firstChild";
    while(node&&node!==root){
      if(!node[side]){node=node.parentNode;continue;}
      node=node[side];
      while(node.nodeType===1){
        if(editorFor(root.ownerDocument,node)!==root||!node[child])return null;
        node=node[child];
      }
      if(node.nodeType!==3||!node.length)continue;
      if(!/^[\t\n\r ]+$/.test(node.data)||preservesLines(node))return node;
      if(!containers.test(node.previousSibling?.localName)&&
          !containers.test(node.nextSibling?.localName))return node;
    }
    return null;
  }
  function lineBlock(node,root){
    for(let el=element(node);el&&el!==root;el=el.parentElement){
      if(containers.test(el.localName)&&style(el).display!=="inline")return el;
    }
    return root;
  }
  function contentRange(r,root){
    const parent=r.startContainer;
    if(parent.nodeType!==1||parent!==r.endContainer||r.endOffset!==r.startOffset+1)return r;
    const selected=parent.childNodes[r.startOffset];
    // Selecting the last item includes its contents, but there is no
    // subsequent line into which its paragraph boundary can be deleted.
    let first=selected,last=selected;
    if(/^(ul|ol|li)$/.test(selected?.localName)){
      if(selected.nextSibling)return r;
      while(/^(ul|ol|li)$/.test(first?.localName))first=first.firstChild;
      while(/^(ul|ol|li)$/.test(last?.localName))last=last.lastChild;
    }
    if(first!==last&&first?.localName==="br"&&last?.localName==="br"&&
       editorFor(root.ownerDocument,first)===root&&editorFor(root.ownerDocument,last)===root){
      r.setStart(first,0);
      r.setEndAfter(last);
    }else if(first?.nodeType===3&&last?.nodeType===3&&first.length&&last.length&&
       editorFor(root.ownerDocument,first)===root&&editorFor(root.ownerDocument,last)===root){
      r.setStart(first,0);
      r.setEnd(last,last.length);
    }
    return r;
  }
  function deletionRange(s,root,back){
    const r=s.getRangeAt(0).cloneRange();
    if(!r.collapsed)return contentRange(r,root);
    const node=r.startContainer,offset=r.startOffset;
    const block=lineBlock(node,root);
    const text=node.nodeType===3;
    const edge=text?(back?offset===0:offset===node.length):true;
    if(edge){
      const adjacent=text?(back?node.previousSibling:node.nextSibling):
        node.childNodes[back?offset-1:offset];
      const trailing=adjacent?.localName==="br"&&!adjacent.nextSibling;
      if(back&&!offset&&node===block&&block.localName==="li"&&
         block.childNodes.length===1&&block.firstChild.localName==="br"&&
         block.parentNode!==root&&!block.previousSibling&&!block.nextSibling){
        r.selectNode(block.parentNode);
        return r;
      }
      if(!back&&trailing&&block!==root&&block.nextSibling&&
         containers.test(block.nextSibling.localName)){
        const other=neighbor(block,root,false);
        if(other){r.setEnd(other,0);return r;}
      }
      // A final br holds a caret position, but paints no further line.
      if(!back&&trailing)return r;
      const rule=adjacent?.localName==="br"&&!back?adjacent.nextSibling:adjacent;
      if(rule?.localName==="hr"){
        r.selectNode(rule);
        if(rule.previousSibling?.localName==="br")r.setStartBefore(rule.previousSibling);
        return r;
      }
      if(adjacent&&/^(img|br|input|select|textarea|video|canvas)$/.test(adjacent.localName)&&
         style(adjacent).display!=="none"){
        r.selectNode(adjacent);
        return r;
      }
      if(block!==root&&!adjacent){
        const sibling=back?block.previousSibling:block.nextSibling;
        if(sibling&&containers.test(sibling.localName)&&editorFor(root.ownerDocument,sibling)===root){
          if(back&&sibling.lastChild?.localName==="br"){
            r.setStartBefore(sibling.lastChild);
            return r;
          }
          if(!back&&sibling.firstChild?.localName==="br"){
            r.setEnd(sibling,0);
            return r;
          }
          if(!text&&node===block){
            const other=neighbor(block,root,back);
            if(other){
              if(back)r.setStart(other,other.length);
              else r.setEnd(other,0);
              return r;
            }
          }
        }
      }
    }
    if(!text)return r;
    const data=node.data;
    if(block!==root&&/[\t\n ]/.test(back?data[offset-1]||"":data[offset]||"")){
      const white=style(node.parentElement).whiteSpace;
      if(white==="pre-line"){
        const match=back?/[ \t]*\n[ \t]*$/.exec(data.slice(0,offset)):
          /^[ \t]*\n[ \t]*/.exec(data.slice(offset));
        if(match){
          if(back)r.setStart(node,match.index);
          else r.setEnd(node,offset+match[0].length);
          return r;
        }
      }
      if(/^(normal|nowrap)$/.test(white)&&
         /^[ \r\n\t]*$/.test(back?data.slice(0,offset):data.slice(offset))){
        const adjacent=back?node.previousSibling:node.nextSibling;
        if(adjacent?.localName==="hr"){
          if(back)r.setStartBefore(adjacent);
          else r.setEndAfter(adjacent);
          return r;
        }
        const other=neighbor(node,root,back);
        if(other&&lineBlock(other,root)!==block){
          if(back)r.setStart(other,other.length);
          else r.setEnd(other,0);
          return r;
        }
      }
    }
    if(back&&offset){
      r.setStart(node,offset-(offset>1&&node.data.codePointAt(offset-2)>65535?2:1));
    }else if(!back&&offset<node.length){
      r.setEnd(node,offset+(node.data.codePointAt(offset)>65535?2:1));
    }else{
      const other=neighbor(node,root,back);
      if(other&&lineBlock(other,root)!==block){
        if(back)r.setStart(other,other.length);
        else r.setEnd(other,0);
      }else if(other&&other.parentNode===node.parentNode){
        // Equivalent carets on opposite sides of a text-node boundary
        // delete the same character. Leave unrelated text nodes intact.
        if(back){
          r.setEnd(other,other.length);
          r.setStart(other,other.length-(other.length>1&&other.data.codePointAt(other.length-2)>65535?2:1));
        }else{
          r.setStart(other,0);
          r.setEnd(other,other.data.codePointAt(0)>65535?2:1);
        }
      }
    }
    return r;
  }

  // Move a single visual line, splitting inline ancestors at the break.
  // Leave the rest of the paragraph and any following blocks in place.
  function moveLine(doc,first,destination,depth=0){
    if(depth>100)return true;
    for(let node=first;node;){
      const next=node.nextSibling;
      if(node.nodeType===3){
        const at=preservesLines(node)?node.data.indexOf("\n"):-1;
        if(at>=0){
          if(at)destination.appendChild(doc.createTextNode(node.data.slice(0,at)));
          node.deleteData(0,at+1);
          if(!node.length)node.remove();
          return true;
        }
      }else if(node.localName==="br"){
        node.remove();
        return true;
      }else if(containers.test(node.localName)||node.getAttribute?.("contenteditable")==="false"){
        return true;
      }else if(node.firstChild&&(node.textContent.includes("\n")||
               node.querySelector("br,p,div,li,dt,dd,[contenteditable=false]"))){
        const part=node.cloneNode(false);
        const stop=moveLine(doc,node.firstChild,part,depth+1);
        if(!node.firstChild)node.remove();
        else part.removeAttribute("id");
        if(part.firstChild)destination.appendChild(part);
        if(stop)return true;
        node=next;
        continue;
      }
      destination.appendChild(node);
      node=next;
    }
    return false;
  }
  function outerChild(node,parent){
    while(node&&node.parentNode!==parent)node=node.parentNode;
    return node;
  }
  function removeEmpty(node,root){
    while(node&&node!==root&&!node.textContent&&!node.querySelector("br,img,hr,input,video")){
      const parent=node.parentElement;
      node.remove();
      node=parent;
    }
  }
  // The default white-space of <pre> belongs to its box. Only carry
  // author formatting across the boundary when moving the children.
  function authorWhiteSpace(node,root){
    const doc=root.ownerDocument;
    for(let el=element(node);el&&el!==root;el=el.parentElement){
      if(el.style.whiteSpace)return true;
      for(const sheet of Array.from(doc.styleSheets)){
        try{
          if(sheet.disabled)continue;
          for(const rule of Array.from(sheet.cssRules)){
            if(rule.style?.whiteSpace&&rule.selectorText&&el.matches(rule.selectorText))return true;
          }
        }catch{} // A cross-origin stylesheet may be opaque.
      }
    }
    return false;
  }
  function joinBlocks(doc,s,r,root){
    const start=r.startContainer,end=r.endContainer;
    const left=lineBlock(start,root),right=lineBlock(end,root);
    if(left===right||/^(td|th)$/.test(left.localName)||/^(td|th)$/.test(right.localName))return false;
    // No preceding line remains if the selected range starts before
    // the first character of a line that is directly inside the host.
    if(left===root&&start.nodeType===3&&r.startOffset===0&&
       (!start.previousSibling||separatesLines(start.previousSibling)))return false;
    if(left!==root&&right!==root&&(left.contains(right)||right.contains(left)))return false;
    const before=outerChild(start,root),after=outerChild(end,root);
    if(!before||!after)return false;
    const offset=r.startOffset;
    const targetSpace=style(left).whiteSpace;
    const sourceSpace=style(element(end)).whiteSpace;
    const source=right===root&&after.localName==="span"?after:right;
    const preserve=sourceSpace!==targetSpace&&
      ((left.localName!=="pre"&&right.localName!=="pre")||authorWhiteSpace(end,root));
    // Delete selected content before moving the first remaining line.
    r.deleteContents();
    if(!root.contains(left)||!root.contains(source))return false;
    // Preserve the following definition or list item when the last term
    // of a definition list has been consumed.
    if(left.localName==="dt"&&!left.textContent&&right.textContent&&
       (right.localName==="dd"||right.localName==="li"&&left.previousElementSibling)){
      removeEmpty(left,root);
      s.collapse(right,0);
      return true;
    }
    if(before!==after){
      while(before.nextSibling&&before.nextSibling!==after&&
            before.nextSibling.nodeType===3&&!before.nextSibling.data.trim())before.nextSibling.remove();
    }
    // A fully consumed item before a nested list must not absorb the
    // nested line or change its indentation.
    if(left.localName==="li"&&right.localName==="li"&&!left.textContent&&
       right.textContent&&right.parentNode!==left.parentNode&&
       listOf(right.parentNode.parentNode,root)){
      removeEmpty(left,root);
      s.collapse(right,0);
      return true;
    }
    if(start.nodeType===3&&/^(normal|nowrap)$/.test(targetSpace)&&/[ \n\r\t]$/.test(start.data))
      start.data=start.data.replace(/[ \n\r\t]+$/,"");
    if(end.nodeType===3&&/^(normal|nowrap)$/.test(sourceSpace)&&/^[ \n\r\t]/.test(end.data))
      end.data=end.data.replace(/^[ \n\r\t]+/,"");
    const line=doc.createDocumentFragment();
    moveLine(doc,source===root?after:source.firstChild,line);
    if(preserve){
      for(const child of Array.from(line.childNodes)){
        if(child.nodeType===3&&!child.length)continue;
        const styled=child.nodeType===3?wrap(doc,child,"span"):child;
        if(styled.style&&!styled.style.whiteSpace)styled.style.whiteSpace=sourceSpace;
      }
    }
    const last=left===root?before:left.lastChild,first=line.firstChild;
    if(left===root)before.after(line);
    else left.appendChild(line);
    // Protect the destination before pruning empty list ancestors.
    if(left!==root&&!left.textContent&&!left.firstElementChild)left.appendChild(doc.createElement("br"));
    removeEmpty(source,root);
    if(root.contains(start))s.collapse(start,Math.min(offset,start.nodeType===3?start.length:start.childNodes.length));
    else s.collapse(left,0);
    if(!preserve&&last?.nodeType===3&&first?.nodeType===3&&last.nextSibling===first&&
       (last.data.endsWith("\u00a0")||first.data.startsWith("\u00a0"))){
      const join=last.length;
      last.appendData(first.data);
      first.remove();
      s.collapse(last,join);
      rebalance(s);
    }else if(last?.nodeType===3&&last.data.endsWith("\u00a0"))rebalance(s,false,last,last.length);
    else if(first?.nodeType===3&&first.data.startsWith("\u00a0"))rebalance(s,false,first,0);
    return true;
  }
  // If the selection consumes the whole preceding line, there is no
  // surviving inline content to join. Continue typing inside the child.
  function lineDestination(r,root){
    if(r.collapsed)return null;
    const start=r.startContainer,end=r.endContainer,offset=r.startOffset;
    if(end.nodeType!==3||end.parentNode?.parentNode!==root||
       !containers.test(end.parentNode.localName))return null;
    let previous;
    if(start===root)previous=offset?root.childNodes[offset-1]:null;
    else if(start.nodeType===3&&start.parentNode===root){
      if(offset)return start.data[offset-1]==="\n"&&preservesLines(start)?end:null;
      previous=start.previousSibling;
    }else return null;
    return !previous||previous.localName==="br"?end:null;
  }
  function eraseLines(s,r,root){
    const end=lineDestination(r,root);
    if(!end)return false;
    r.deleteContents();
    s.collapse(end,0);
    return true;
  }
  function deleteSelection(doc,s,root,back,r){
    if(eraseLines(s,r,root))return true;
    if(!r.collapsed&&joinBlocks(doc,s,r,root))return true;
    if(r.collapsed){
      s.modify("extend",back?"backward":"forward","character");
      if(!s.rangeCount||s.isCollapsed||host(doc,s)!==root)return false;
    }else{
      s.removeAllRanges();
      s.addRange(r);
    }
    const selected=s.getRangeAt(0);
    const parent=selected.startContainer;
    const child=parent.nodeType===1&&parent===selected.endContainer&&
      selected.endOffset===selected.startOffset+1?parent.childNodes[selected.startOffset]:null;
    const block=lineBlock(parent,root);
    if(back&&child&&/^(ul|ol)$/.test(child.localName)&&!child.textContent&&
       /^(ol|ul)$/.test(parent.localName)&&child.children.length===1&&child.firstChild.localName==="li"){
      const item=child.firstChild;
      child.replaceWith(item);
      s.collapse(item,0);
      return true;
    }
    const inline=element(parent);
    const rule=child?.localName==="hr"?child:
      child?.localName==="br"?child.nextSibling:null;
    const before=rule?.previousSibling,after=rule?.nextSibling;
    s.deleteFromDocument();
    if(rule?.localName==="hr"&&!root.contains(rule)){
      if(before?.nodeType===3&&/[ \n\r\t]$/.test(before.data)&&
         !preservesLines(before))before.data=before.data.replace(/[ \n\r\t]+$/,"");
      if(after?.nodeType===3&&/^[ \n\r\t]/.test(after.data)&&
         !preservesLines(after))after.data=after.data.replace(/^[ \n\r\t]+/,"");
    }
    const focus=s.focusNode;
    if(focus?.nodeType===3&&/^[ \t]+$/.test(focus.data)&&
       /^(normal|pre-line|nowrap)$/.test(style(focus.parentElement).whiteSpace)){
      let outer=focus;
      while(outer.parentNode!==root&&inlineTags.test(outer.parentNode?.localName)&&
            !outer.previousSibling&&!outer.nextSibling)outer=outer.parentNode;
      if((!outer.previousSibling||separatesLines(outer.previousSibling))&&
         (!outer.nextSibling||separatesLines(outer.nextSibling))){
        const index=Array.prototype.indexOf.call(focus.parentNode.childNodes,focus);
        const box=focus.parentNode;
        focus.replaceWith(doc.createElement("br"));
        s.collapse(box,index);
        return true;
      }
    }
    if(child&&/^(img|br|hr|input|select|textarea|video|canvas)$/.test(child.localName)){
      const at=s.focusOffset,previous=parent.childNodes[at-1],next=parent.childNodes[at];
      if(next?.nodeType===3&&/^[ \u00a0]/.test(next.data))rebalance(s,true,next,0);
      else if(previous?.nodeType===3)rebalance(s,false,previous,previous.length);
    }else if(focus?.nodeType===3&&focus.length){
      // The upstream text boundary is the canonical caret. Rebalance the
      // downstream run without normalizing or merging author text nodes.
      const at=s.focusOffset;
      const left=at===0?focus.previousSibling:focus;
      const right=at===focus.length?focus.nextSibling:focus;
      if(left?.nodeType===3&&right?.nodeType===3&&left!==right){
        s.collapse(left,left.length);
        if(/^[ \u00a0]/.test(right.data))rebalance(s,true,right,0);
      }else if(at>0&&at<focus.length&&
          (focus.previousSibling?.nodeType===3||focus.nextSibling?.nodeType===3))
        rebalance(s,true,focus,at);
      else rebalance(s);
    }else rebalance(s);
    if(inline!==root&&inline?.localName==="span"&&!inline.textContent&&!inline.firstElementChild&&!inline.attributes.length&&inline.parentNode){
      const box=inline.parentNode,index=Array.prototype.indexOf.call(box.childNodes,inline);
      inline.remove();
      s.collapse(box,index);
    }
    if(root.contains(block)&&!block.firstChild){
      block.appendChild(doc.createElement("br"));
      s.collapse(block,0);
    }
    return true;
  }

  // The input controller dispatches a trusted, cancellable beforeinput.
  // Snapshot its target before author listeners run, then perform rich-text
  // edits only if the event was not cancelled. The plain value editor
  // cannot represent DOM ranges or line boundaries.
  const edits=new WeakMap(),softBreak=new WeakSet(),typing=new WeakMap();
  window.addEventListener("keydown",event=>{
    if(!event.isTrusted||event.key!=="Enter")return;
    if(event.shiftKey)softBreak.add(event.target);
    else softBreak.delete(event.target);
  },true);
  window.addEventListener("keyup",event=>{
    if(event.isTrusted&&event.key==="Enter")softBreak.delete(event.target);
  },true);
  if(typeof InputEvent==="function"&&!("dataTransfer" in InputEvent.prototype)){
    Object.defineProperty(InputEvent.prototype,"dataTransfer",{
      configurable:true,enumerable:true,get(){return null}
    });
  }
  if(typeof InputEvent==="function"&&!InputEvent.prototype.getTargetRanges){
    Object.defineProperty(InputEvent.prototype,"getTargetRanges",{
      configurable:true,enumerable:true,writable:true,
      value:function getTargetRanges(){
        const entry=edits.get(this);
        return entry&&this.eventPhase?[entry.snapshot]:[];
      }
    });
  }
  window.addEventListener("beforeinput",event=>{
    if(!event.isTrusted||!event.cancelable)return;
    const deleting=/^deleteContent(Backward|Forward)$/.test(event.inputType);
    if(!deleting&&!/^(insertLineBreak|insertParagraph|insertText)$/.test(event.inputType))return;
    const root=event.target,doc=root.ownerDocument;
    if(!doc||editorFor(doc,root)!==root)return;
    const s=doc.getSelection();
    if(!s?.rangeCount||host(doc,s)!==root)return;
    const back=event.inputType==="deleteContentBackward";
    const r=deleting?deletionRange(s,root,back):contentRange(s.getRangeAt(0).cloneRange(),root);
    const target=r.cloneRange();
    const destination=deleting&&lineDestination(r,root);
    if(destination&&!r.endOffset)target.setEndBefore(destination.parentNode);
    const {startContainer,startOffset,endContainer,endOffset}=target;
    const snapshot=new StaticRange({startContainer,startOffset,endContainer,endOffset});
    edits.set(event,{doc,root,s,back,deleting,snapshot});
  },true);
  window.addEventListener("beforeinput",event=>{
    const entry=edits.get(event);
    if(!entry||event.defaultPrevented)return;
    const {doc,root,s,back,deleting}=entry;
    event.preventDefault();
    if(!s.rangeCount||host(doc,s)!==root||busy.has(doc))return;
    busy.add(doc);
    try{
      const previous=typing.get(root);
      typing.delete(root);
      if(deleting){
        // Author handlers can move the selection during beforeinput.
        // The StaticRange remains a snapshot, but the edit uses the live caret.
        if(deleteSelection(doc,s,root,back,deletionRange(s,root,back)))emit(root,event.inputType);
      }else if(event.inputType==="insertText"){
        // Replacing a selection in a link or continuing to type inside
        // it retains the typing style until the insertion point moves.
        if(!previous||previous.node!==s.focusNode||previous.offset!==s.focusOffset)
          outsideLink(s,root);
        apply(doc,"inserttext",event.data??"");
        if(s.isCollapsed&&s.focusNode?.parentElement?.closest("a[href]"))
          typing.set(root,{node:s.focusNode,offset:s.focusOffset});
      }else{
        const soft=softBreak.has(root)||root.getAttribute("contenteditable")==="plaintext-only"||
          blockOf(s.focusNode,root)?.localName==="pre";
        apply(doc,soft?"insertlinebreak":"insertparagraph","");
      }
    }finally{busy.delete(doc)}
  });

  // Convert rich clipboard/command markup in an inert template. A
  // plaintext host accepts the rendered text and explicit line breaks
  // without adopting any of the input's elements or event handlers.
  function plainFragment(doc,value,point){
    const template=doc.createElement("template");
    template.innerHTML=value;
    let output="",space=false,breakBefore=false;
    // Use an explicit stack so deeply nested markup does not consume
    // the JavaScript call stack. A null entry ends a block.
    const stack=[];
    function children(parent,white){
      for(let node=parent.lastChild;node;node=node.previousSibling)stack.push({node,white});
    }
    children(template.content,"normal");
    while(stack.length){
      const entry=stack.pop();
      if(!entry){breakBefore=true;continue;}
      const {node,white}=entry;
      if(node.nodeType===3){
        const pre=/^(pre|pre-wrap|break-spaces)$/.test(white);
        const text=pre?node.data:node.data.replace(white==="pre-line"?/[ \t\r\f]+/g:/[ \t\r\n\f]+/g," ");
        for(const ch of text){
          if(!pre&&ch===" "){space=true;continue;}
          if(breakBefore&&output&&!output.endsWith("\n"))output+="\n";
          else if(space&&output&&!output.endsWith("\n")&&ch!=="\n")output+=" ";
          breakBefore=space=false;
          output+=ch;
        }
        continue;
      }
      if(node.nodeType!==1||node.hidden||node.style?.display==="none"||
         /^(head|title|script|style|noscript|noframes|template)$/.test(node.localName))continue;
      if(node.localName==="br"){output+="\n";space=breakBefore=false;continue;}
      const block=separatesLines(node)||node.style?.display==="block";
      if(block)breakBefore=true;
      const mode=node.style?.whiteSpace||(node.localName==="pre"?"pre":white);
      if(block)stack.push(null);
      children(node,mode);
    }
    const fragment=doc.createDocumentFragment(),white=style(element(point)).whiteSpace;
    if(!/^(pre|pre-wrap|break-spaces)$/.test(white))
      output=output.replace(/  /g,"\u00a0 ");
    if(preservesLines(point)){
      if(output)fragment.appendChild(doc.createTextNode(output));
    }else{
      let first=true;
      for(const line of output.split("\n")){
        if(!first)fragment.appendChild(doc.createElement("br"));
        if(line)fragment.appendChild(doc.createTextNode(line));
        first=false;
      }
    }
    return fragment;
  }

  function includeSelectedInline(r,root){
    // Replacing a fully selected inline element with an atomic box
    // consumes its wrapper. Keep partially selected ancestors intact.
    const edge=start=>{
      let node=start?r.startContainer:r.endContainer;
      const offset=start?r.startOffset:r.endOffset;
      if(offset!==(start?0:node.nodeType===3?node.length:node.childNodes.length))return;
      if(node.nodeType===3){
        if(start?node.previousSibling:node.nextSibling)return;
        node=node.parentElement;
      }
      while(node&&node!==root&&inlineTags.test(node.localName)){
        if(start)r.setStartBefore(node);
        else r.setEndAfter(node);
        if(start?node.previousSibling:node.nextSibling)return;
        node=node.parentElement;
      }
    };
    edge(true);
    edge(false);
  }

  // Keyboard typing at either outer edge of a link should not extend
  // the hyperlink. Respect text on the other side of inline boundaries
  // and never move out of the current editing host.
  function outsideLink(s,root){
    if(!s.isCollapsed)return;
    let node=s.focusNode;
    let start=s.focusOffset===0;
    let end=s.focusOffset===(node.nodeType===3?node.length:node.childNodes.length);
    while(node&&node!==root&&(start||end)){
      if(node.localName==="a"&&node.hasAttribute("href")){
        const parent=node.parentNode;
        if(editorFor(root.ownerDocument,parent)!==root||style(node).display!=="inline")return;
        const index=Array.prototype.indexOf.call(parent.childNodes,node);
        s.collapse(parent,start?index:index+1);
        return;
      }
      start=start&&!node.previousSibling;
      end=end&&!node.nextSibling;
      node=node.parentNode;
    }
  }

  // A DOM range can point inside a void element. Map it to a visible
  // caret before the element instead of creating unrendered children.
  function beforeVoid(r,root){
    const node=r.startContainer;
    if(!r.collapsed||node===root||!node.parentNode||
       !/^(area|base|br|col|embed|hr|img|input|link|meta|source|track|wbr)$/.test(node.localName))return;
    const block=style(node).display==="block";
    let prev=node.previousSibling,stop=node;
    if(!block){
      if(prev?.nodeType===3&&/^[ \n\t]+$/.test(prev.data)&&!preservesLines(prev)){
        if(node.localName==="br"||node.localName==="wbr") {
          const ws=prev;
          prev=prev.previousSibling;
          ws.remove();
        }else prev.data=" ";
      }
      while(prev&&inlineTags.test(prev.localName)&&!prev.firstChild&&
            style(prev).display==="inline"&&editorFor(root.ownerDocument,prev)===root){
        stop=prev;
        prev=prev.previousSibling;
      }
      while(prev&&inlineTags.test(prev.localName)&&prev.lastChild)prev=prev.lastChild;
    }
    if(!block&&prev?.nodeType===3&&editorFor(root.ownerDocument,prev)===root)r.setStart(prev,prev.length);
    else r.setStartBefore(node.localName==="br"||node.localName==="input"?node:stop);
    r.collapse(true);
  }

  function apply(doc,key,value) {
    if(modes[key]){
      const state=config(doc);
      if(key==="defaultparagraphseparator"){
        const tag=value.toLowerCase();
        if(tag!=="div"&&tag!=="p")return false;
        state.paragraph=tag;
      }else state.css=(key==="stylewithcss")!==(value.toLowerCase()==="false");
      return true;
    }
    const s=doc.getSelection(),el=host(doc,s);
    if(el&&/^(INPUT|TEXTAREA)$/.test(el.tagName)){
      return editControl(doc,el,key,value);
    }
    if(key==="selectall"){
      const root=el||doc.body||doc.documentElement;
      if(!root)return false;
      s.selectAllChildren(root);
      return true;
    }
    if(!s.rangeCount)s.collapse(el,el.childNodes.length);
    let r=s.getRangeAt(0);
    if(key==="inserttext")beforeVoid(r,el);
    if(key==="inserttext"&&eraseLines(s,r,el))r=s.getRangeAt(0);
    if(key==="delete"||key==="forwarddelete"){
      const back=key==="delete";
      if(!deleteSelection(doc,s,el,back,deletionRange(s,el,back)))return true;
      emit(el,key==="delete"?"deleteContentBackward":"deleteContentForward");
      return true;
    }
    if(marks[key]||values[key]||key==="createlink"||key==="unlink"||key==="removeformat"){
      return format(doc,key,value,s,r,el);
    }
    if(lists[key]||alignment[key]||key==="formatblock"||key==="indent"||key==="outdent"){
      return blockAction(doc,key,value,s,r,el);
    }
    if(key==="insertparagraph"||key==="inserttext"&&value==="\n")return paragraph(doc,r,s,el);
    if(key==="insertlinebreak")return lineBreak(doc,r,s,el);
    const pending=current(doc,s);
    if(key==="inserttext"&&!pending&&r.startContainer.nodeType===3&&r.startContainer===r.endContainer&&
       !value.includes("\n")){
      const node=r.startContainer,start=r.startOffset;
      node.replaceData(start,r.endOffset-start,value);
      s.collapse(node,start+value.length);
      // Rebalance both edges of the inserted text independently. The
      // normalized runs have the same UTF-16 length, so the caret is stable.
      if(value)rebalance(s,true);
      if(start!==s.focusOffset&&!/^[ \u00a0]+$/.test(value))rebalance(s,true,node,start);
      emit(el,"insertText",value);
      return true;
    }
    let item,input;
    switch(key){
      case "insertimage":
        if(!value)return false;
        if(!r.collapsed){
          includeSelectedInline(r,el);
          if(joinBlocks(doc,s,r,el))r=s.getRangeAt(0);
        }
        item=doc.createElement("img");
        item.setAttribute("src",value);
        input="insertImage";
        break;
      case "inserthtml":
        item=el.getAttribute("contenteditable")?.toLowerCase()==="plaintext-only"?
          plainFragment(doc,value,r.startContainer):r.createContextualFragment(value);
        input="insertHTML";
        break;
      case "inserthorizontalrule":
        item=doc.createElement("hr");
        input="insertHorizontalRule";
        break;
      case "inserttext":
        item=doc.createTextNode(value);
        input="insertText";
        break;
      default:return false;
    }
    r.deleteContents();
    const container=r.startContainer;
    if(container.nodeType===1&&container.childNodes.length===1&&container.firstChild.localName==="br"&&
       (key!=="inserthtml"||item.textContent||item.firstElementChild)){
      container.firstChild.remove();
      r.setStart(container,0);
      r.collapse(true);
    }
    const last=item.nodeType===11?item.lastChild:item;
    if(!last){
      s.collapse(r.startContainer,r.startOffset);
      return true;
    }
    r.insertNode(item);
    if(key==="inserttext"){
      if(pending){
        for(const k of Object.keys(pending))mark(doc,item,k,pending[k],el);
        config(doc).pending=null;
      }
      s.collapse(item,item.length);
      if(value)rebalance(s,true);
    }else{
      if(last.localName==="img"&&last.previousSibling?.nodeType===3)
        rebalance(s,true,last.previousSibling,last.previousSibling.length);
      r.setStartAfter(last);r.collapse(true);
      s.removeAllRanges();s.addRange(r);
    }
    emit(el,input,key==="inserttext"?value:null);
    return true;
  }

  return {
    forgetHistory(el){history.delete(el);},
    getDesignMode(){return design.has(this)?"on":"off"},
    setDesignMode(v){v=String(v).toLowerCase();if(v==="on")design.add(this);else if(v==="off")design.delete(this)},
    queryCommandSupported(command){return !!commands[keyOf(command)]},
    queryCommandEnabled(command){return enabled(this,keyOf(command))},
    queryCommandState(command){return query(this,keyOf(command),"state")},
    queryCommandIndeterm(command){return query(this,keyOf(command),"indeterm")},
    queryCommandValue(command){return query(this,keyOf(command),"value")},
    execCommand(command,showUI=false,value="") {
      const key=keyOf(command);
      if(busy.has(this)||!enabled(this,key))return false;
      busy.add(this);
      try{return apply(this,key,key==="inserthtml"?value:String(value))}
      finally{busy.delete(this)}
    }
  };
}
