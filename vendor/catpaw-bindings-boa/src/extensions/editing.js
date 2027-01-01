(WeakSet, String, WeakMap) => {
  "use strict";
  const design = new WeakSet(), busy = new WeakSet(), settings = new WeakMap();
  const marks = {__proto__:null, bold:"b",italic:"i",underline:"u",strikethrough:"s",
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
  const blocks = /^(address|blockquote|dd|div|dt|h[1-6]|p|pre)$/;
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
      return ["inserttext","insertlinebreak","insertparagraph","delete","forwarddelete"].includes(key);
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
          if(from<to)runs.push({node:n,from,to});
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
      const name=blockOf(el,root)?.localName;
      return name&&blocks.test(name)?name:"";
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
    const runs=nodesIn(r,root);
    let saw=false,first,previous;
    for(let i=0;i<runs.length||i===0;i++){
      const el=element(runs[i]?.node||r.startContainer);
      if(!el||el===previous)continue;
      previous=el;
      let v=effective(el,key,root);
      if(kind==="value")return v;
      if(alignment[key])v=v===alignment[key];
      if(kind==="state"&&!v)return false;
      if(kind==="indeterm"&&saw&&first!==v)return true;
      first=v;
      saw=true;
    }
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
        (key==="strikethrough"&&name==="strike");
      let attr;
      if(key==="bold")attr="font-weight";
      if(key==="italic")attr="font-style";
      if(key==="underline"||key==="strikethrough")attr="text-decoration";
      if(key==="superscript"||key==="subscript")attr="vertical-align";
      const styled=attr&&at.style.getPropertyValue(attr);
      if(remove||styled){
        splitAt(node,at);
        if(remove)unwrap(at);
        else {
          at.style.removeProperty(attr);
          if(!at.style.cssText)at.removeAttribute("style");
          if(at.localName==="span"&&!at.attributes.length)unwrap(at);
        }
      }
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
    const css=config(doc).css;
    if(!css&&marks[key]){
      wrap(doc,node,marks[key]);
      return;
    }
    if(!css&&["forecolor","fontname","fontsize"].includes(key)){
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
    const type=key==="createlink"?"insertLink":key==="unlink"?"formatRemove":
      "format"+key[0].toUpperCase()+key.slice(1);
    emit(root,type,key==="createlink"?value:null);
    return true;
  }
  function collectBlock(doc,node,root,tag){
    let item=node;
    while(item&&item!==root&&item.parentNode!==root)item=item.parentNode;
    const block=doc.createElement(tag);
    if(!item||item===root){root.appendChild(block);block.appendChild(doc.createElement("br"));return block}
    const isInline=n=>n&&!(n.nodeType===1&&containers.test(n.localName));
    while(isInline(item.previousSibling))item=item.previousSibling;
    root.insertBefore(block,item);
    while(isInline(item)){const next=item.nextSibling;block.appendChild(item);item=next}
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
    const points=runs.length?runs.map(run=>run.node):[start];
    const selected=[];
    for(const point of points){
      let block=blockOf(point,root);
      if(!block){
        if(key==="outdent")continue;
        if(alignment[key]&&effective(element(point),key,root)===alignment[key])continue;
        block=collectBlock(doc,point,root,config(doc).paragraph);
      }
      if(!selected.includes(block))selected.push(block);
    }
    let previousList=null;
    for(let block of selected){
      if(!root.contains(block))continue;
      if(lists[key]){
        const list=listOf(block,root);
        if(list&&list.localName===lists[key]&&block.localName==="li"){
          splitAt(block,list);
          unwrap(list);
          rename(doc,block,config(doc).paragraph);
        }else if(list){
          rename(doc,list,lists[key]);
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
        wrap(doc,block,"blockquote");
      }else if(key==="outdent"){
        const quote=block.closest("blockquote");
        if(quote&&quote!==root&&root.contains(quote))unwrap(quote);
        else block.style.removeProperty("margin-inline-start");
      }else if(alignment[key]){
        if(config(doc).css)block.style.textAlign=alignment[key];
        else block.setAttribute("align",alignment[key]);
      }
    }
    if(root.contains(start)&&root.contains(end)&&start.nodeType===3&&end.nodeType===3)
      s.setBaseAndExtent(start,so,end,eo);
    emit(root,"format"+key[0].toUpperCase()+key.slice(1));
    return true;
  }
  function paragraph(doc,r,s,root){
    r.deleteContents();
    const block=blockOf(r.startContainer,root);
    const source=block||root;
    const tail=doc.createRange();
    tail.setStart(r.startContainer,r.startOffset);
    tail.setEnd(source,source.childNodes.length);
    const rest=tail.extractContents();
    const tag=block&&/^(p|div|li|h[1-6])$/.test(block.localName)?block.localName:config(doc).paragraph;
    const next=doc.createElement(tag);
    next.appendChild(rest);
    if(!next.firstChild||(!next.textContent&&!next.querySelector("br,img")))next.appendChild(doc.createElement("br"));
    if(block&&/^(p|div|li|h[1-6])$/.test(block.localName)){
      if(!block.textContent&&!block.querySelector("br,img"))block.appendChild(doc.createElement("br"));
      block.after(next);
    }else{
      if(!source.textContent&&!source.querySelector("br,img")){
        const first=doc.createElement(tag);first.appendChild(doc.createElement("br"));source.appendChild(first);
      }
      source.appendChild(next);
    }
    s.collapse(next,0);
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
  function rebalance(s){
    const text=s.focusNode;
    if(!s.isCollapsed||text?.nodeType!==3||!text.parentElement)return;
    const data=text.data,offset=s.focusOffset;
    if(!data.length){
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
    for(let node=text;node;node=node.parentElement){
      if((start===0&&node.previousSibling&&node.previousSibling.localName!=="br")||
         (end===data.length&&node.nextSibling&&node.nextSibling.localName!=="br"))return;
      if(node.parentElement===null||node.parentElement.hasAttribute("contenteditable")||
          containers.test(node.parentElement.localName))break;
    }
    const style=getComputedStyle(text.parentElement);
    if(["pre","pre-wrap","break-spaces"].includes(style.whiteSpace))return;
    const left=start===0&&(!text.previousSibling||text.previousSibling.localName==="br");
    const right=end===data.length&&(!text.nextSibling||text.nextSibling.localName==="br");
    let run="";
    for(let i=start;i<end;i++){
      const hard=(i===start&&left)||(i===end-1&&right)||(end-start>1&&(i-start)%2===0);
      run+=hard?"\u00a0":" ";
    }
    if(run!==data.slice(start,end)){
      text.replaceData(start,end-start,run);
      s.collapse(text,offset);
    }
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
    const r=s.getRangeAt(0);
    if(key==="delete"||key==="forwarddelete"){
      if(r.collapsed)s.modify("extend",key==="delete"?"backward":"forward","character");
      if(s.rangeCount&&!s.isCollapsed&&host(doc,s)===el){
        s.deleteFromDocument();
        rebalance(s);
      }
      if(!el.firstChild)el.appendChild(doc.createElement("br"));
      emit(el,key==="delete"?"deleteContentBackward":"deleteContentForward");
      return true;
    }
    if(marks[key]||values[key]||key==="createlink"||key==="unlink"||key==="removeformat"){
      return format(doc,key,value,s,r,el);
    }
    if(lists[key]||alignment[key]||key==="formatblock"||key==="indent"||key==="outdent"){
      return blockAction(doc,key,value,s,r,el);
    }
    if(key==="insertparagraph")return paragraph(doc,r,s,el);
    const pending=current(doc,s);
    if(key==="inserttext"&&!pending&&r.startContainer.nodeType===3&&r.startContainer===r.endContainer&&
       !value.includes("\n")){
      const node=r.startContainer,start=r.startOffset;
      node.replaceData(start,r.endOffset-start,value);
      s.collapse(node,start+value.length);
      emit(el,"insertText",value);
      return true;
    }
    let item,input;
    switch(key){
      case "insertimage":
        if(!value)return false;
        item=doc.createElement("img");
        item.setAttribute("src",value);
        input="insertImage";
        break;
      case "inserthtml":
        item=r.createContextualFragment(value);
        input="insertHTML";
        break;
      case "insertlinebreak":
        item=doc.createElement("br");
        input="insertLineBreak";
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
    if(el.childNodes.length===1&&el.firstChild.localName==="br"&&key!=="insertlinebreak"){
      el.firstChild.remove();
      r.setStart(el,0);
      r.collapse(true);
    }
    const last=item.nodeType===11?item.lastChild:item;
    r.insertNode(item);
    if(key==="inserttext"){
      if(pending){
        for(const k of Object.keys(pending))mark(doc,item,k,pending[k],el);
        config(doc).pending=null;
      }
      s.collapse(item,item.length);
    }else if(last){
      if(key==="insertlinebreak"&&(!last.nextSibling||last.nextSibling.nodeType===3&&!last.nextSibling.length))
        last.after(doc.createElement("br"));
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
