// Test descriptor inspection and JS handle lifetimes directly on the CDP wire.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {createServer} from "node:http";
import {once} from "node:events";
import {resolve,join,toNamespacedPath} from "node:path";
import {tmpdir} from "node:os";
import {mkdtemp,readFile,unlink,rmdir} from "node:fs/promises";
import {createInterface} from "node:readline";

const child=spawn(resolve(process.argv[2]),["serve","--cdp","--port","0"],
  {stdio:["ignore","ignore","pipe"]});
const stderr=createInterface({input:child.stderr});
let ws;
try {
  const [first]=await once(stderr,"line");
  const base=first.match(/http:\/\/[^ ]+/)[0];
  const [target]=await (await fetch(base+"/json/list")).json();
  const pending=new Map(),notifications=[];
  let onDialog=null;
  let seq=0;
  async function connect(url){
    ws=new WebSocket(url);
    await once(ws,"open");
    ws.onmessage=({data})=>{
    const r=JSON.parse(data),callback=pending.get(r.id);
    if(r.method)notifications.push(r);
    if(r.method==="Page.javascriptDialogOpening"&&onDialog)onDialog(r.params);
      if (callback){pending.delete(r.id);callback(r);}
    };
  }
  await connect(target.webSocketDebuggerUrl);
  function send(method,params={},sessionId){
    return new Promise((resolve,reject)=>{
      const id=++seq;
      const timer=setTimeout(()=>reject(new Error("Timed out on "+method)),6000);
      pending.set(id,r=>{
        clearTimeout(timer);
        if(r.error)reject(new Error(r.error.message));
        else resolve(r.result);
      });
      ws.send(JSON.stringify({id,method,params,sessionId}));
    });
  }
  const run=async (expression,extra={})=>send("Runtime.evaluate",{expression,...extra});
  for(const awaitPromise of [false,true]){
    for(const [expression,expected] of [["void 0",{type:"undefined"}],
        ["null",{type:"object",subtype:"null",description:"null",value:null}],
        ["true",{type:"boolean",value:true}],["'string'",{type:"string",value:"string"}],
        ["42",{type:"number",value:42}],["1.5",{type:"number",value:1.5}],
        ["1e80",{type:"number",value:1e80}]]){
      assert.deepEqual((await run(expression,{awaitPromise})).result,expected);
    }
    for(const n of ["NaN","Infinity","-Infinity","-0"]){
      assert.deepEqual((await run(n,{awaitPromise})).result,{type:"number",unserializableValue:n,description:n});
    }
    assert.equal((await run("throw 42",{awaitPromise})).exceptionDetails.exception.value,42);
  }
  await run("queueMicrotask(()=>self.afterPrimitive=17);false");
  assert.equal((await run("self.afterPrimitive")).result.value,17);
  const {result}=await run("window.calls=0;({n:3,get counted(){calls++;return 6},[Symbol.iterator]:null})",
    {objectGroup:"inspected"});
  const objectId=result.objectId;
  const {result:props}=await send("Runtime.getProperties",{objectId,ownProperties:true});
  assert.deepEqual(props.map(x=>x.name),["n","counted","Symbol(Symbol.iterator)"]);
  assert.equal(props[1].get.type,"function");
  assert.equal(props[2].symbol.type,"symbol");
  assert.equal((await run("window.calls")).result.value,0);
  const accessors=await send("Runtime.getProperties",{objectId,ownProperties:true,accessorPropertiesOnly:true});
  assert.deepEqual(accessors.result.map(d=>d.name),["counted"]);
  await send("Runtime.releaseObjectGroup",{objectGroup:"inspected"});
  await assert.rejects(send("Runtime.getProperties",{objectId}),/Could not find object/);
  await assert.rejects(send("Runtime.getProperties"));
  await assert.rejects(send("Runtime.callFunctionOn",{functionDeclaration:"()=>1"}));
  await assert.rejects(send("DOM.describeNode"));
  // Reusing an expression must re-read live state, instantiate fresh
  // objects and preserve single-pass root toJSON and getter behavior.
  await run("self.probeCount=0;self.jsonReads=0");
  const live="({get value(){return ++self.probeCount}})";
  for(let i=1;i<=5;i++){
    const r=await run(live,{returnByValue:true,awaitPromise:i%2===0});
    assert.deepEqual(r.result.value,{value:i});
  }
  const mapped=await run("({toJSON(key){return [key,++self.jsonReads]}})",{returnByValue:true});
  assert.deepEqual(mapped.result.value,["",1]);
  assert.equal((await run("typeof lateBinding")).result.value,"undefined");
  await run("let lateBinding=17");
  assert.equal((await run("typeof lateBinding")).result.value,"number");
  const make="(()=>({}))()";
  const objA=(await run(make)).result.objectId,objB=(await run(make)).result.objectId;
  assert.ok(objA && objB && objA!==objB);
  const same=await send("Runtime.callFunctionOn",{objectId:objA,functionDeclaration:"function(x){return this===x}",arguments:[{objectId:objB}],returnByValue:true});
  assert.equal(same.result.value,false);
  console.log("Repeated expressions, live bindings, fresh objects and by-value reads passed");
  assert.equal((await run("-0")).result.unserializableValue,"-0");
  const {exceptionDetails:e}=await run("function outer(){throw new TypeError('problem')}\nouter()\n//# sourceURL=fragment.js");
  assert.equal(e.exception.className,"TypeError");
  assert.equal(e.stackTrace.callFrames[0].functionName,"outer");
  assert.equal(e.stackTrace.callFrames[0].url,"fragment.js");
  await assert.rejects(run("const a={};a.self=a;a",{returnByValue:true}),/chain is too long/);
  console.log("CDP descriptor flags, symbols, releases, exceptions and by-value cycles passed");
  await run(`document.body.innerHTML='<textarea></textarea>';
    const editField=document.querySelector('textarea');
    const steps=[];
    editField.focus();
    for(const type of ['keydown','keypress','input','keyup']) editField.addEventListener(type,()=>steps.push(type));`);
  const enter=(type,text="")=>send("Input.dispatchKeyEvent",{type,key:"Enter",code:"Enter",text});
  await enter("keyDown");
  assert.equal((await run("editField.value")).result.value,"");
  await enter("char","\r");
  await enter("keyUp");
  assert.equal((await run("editField.value")).result.value,"\n");
  assert.equal((await run("steps.join(',')")).result.value,"keydown,keypress,input,keyup");
  await enter("keyDown","\r");
  await enter("keyUp");
  assert.equal((await run("editField.value")).result.value,"\n\n");
  await run("editField.value='A😀B';editField.setSelectionRange(1,3)");
  await send("Input.insertText",{text:"é"});
  assert.equal((await run("[editField.value,editField.selectionStart,editField.selectionEnd].join('|')")).result.value,"AéB|2|2");
  await send("Input.dispatchKeyEvent",{type:"rawKeyDown",key:"ArrowLeft",code:"ArrowLeft"});
  await send("Input.insertText",{text:"好"});
  assert.equal((await run("editField.value")).result.value,"A好éB");
  await send("Input.dispatchKeyEvent",{type:"rawKeyDown",key:"a",code:"KeyA",modifiers:2});
  assert.equal((await run("[editField.selectionStart,editField.selectionEnd].join()")).result.value,"0,4");
  await run("editField.addEventListener('beforeinput',e=>e.preventDefault(),{once:true})");
  await send("Input.insertText",{text:"ignored"});
  assert.equal((await run("editField.value")).result.value,"A好éB");
  await run(`document.body.innerHTML='<button style="height:44px;width:110px">Go</button>';
    const mouseLog=[];
    for(const type of ["mousedown","mouseup","click"])document.body.addEventListener(type,()=>mouseLog.push(type))`);
  const click=(type,button)=>send("Input.dispatchMouseEvent",{type,button,x:20,y:20,clickCount:1});
  await send("Input.dispatchMouseEvent",{type:"mouseMoved",x:20,y:20});
  // Bare :hover and :active have a link-only quirk on a BackCompat document.
  assert.equal((await run("document.querySelector('button').matches('button:hover') && document.body.matches('body:hover')")).result.value,true);
  assert.equal((await run("document.querySelector('button').matches(':hover')")).result.value, (await run("document.compatMode")).result.value==="CSS1Compat");
  await click("mousePressed","left");
  assert.equal((await run("document.querySelector('button').matches('button:active')")).result.value,true);
  await click("mouseReleased","none");
  assert.equal((await run("document.querySelector('button').matches('button:active')")).result.value,false);
  assert.equal((await run("mouseLog.join()")).result.value,"mousedown");
  await click("mousePressed","left");
  await click("mouseReleased","left");
  assert.equal((await run("mouseLog.join()")).result.value,"mousedown,mousedown,mouseup,click");
  await run("document.body.innerHTML='<input type=file>'");
  const uploadInput=(await run("document.querySelector('input')")).result.objectId;
  await assert.rejects(send("DOM.setFileInputFiles",{objectId:uploadInput,files:[resolve('file.txt')]}),/allow-local-files/);
  await send("DOM.setFileInputFiles",{objectId:uploadInput,files:[]});
  assert.equal((await run("document.querySelector('input').files.length")).result.value,0);
  await run("document.body.innerHTML='<div draggable=true id=dragSource>Drag</div><div id=dragTarget>Target</div>'; dragSource.ondragstart=e=>e.dataTransfer.setData('text/plain','leaf'); dragTarget.ondragover=e=>e.preventDefault(); dragTarget.ondrop=e=>{e.preventDefault();dragTarget.textContent=e.dataTransfer.getData('text/plain')};");
  const point=async id=>(await run("(r=>({x:r.left+8,y:r.top+r.height/2}))(document.getElementById('"+id+"').getBoundingClientRect())",{returnByValue:true})).result.value;
  const from=await point("dragSource"), to=await point("dragTarget");
  await send("Input.setInterceptDrags",{enabled:true});
  await send("Input.dispatchMouseEvent",{type:"mousePressed",button:"left",buttons:1,...from});
  await send("Input.dispatchMouseEvent",{type:"mouseMoved",button:"left",buttons:1,...to});
  const dragData=notifications.find(e=>e.method==="Input.dragIntercepted")?.params.data;
  assert.equal(dragData.items[0].data,"leaf");
  await send("Input.setInterceptDrags",{enabled:false});
  for(const type of ["dragEnter","dragOver","drop"])await send("Input.dispatchDragEvent",{type,...to,data:dragData});
  assert.equal((await run("dragTarget.textContent")).result.value,"leaf");
  console.log("CDP drag interception, drop and local upload permission passed");
  await send("Page.enable");
  await send("Runtime.enable");
  await run("document.body.innerHTML='<iframe id=owner style=margin:32px srcdoc=\"<button>in-frame</button>\"></iframe>'");
  const sub=(await send("Page.getFrameTree")).frameTree.childFrames[0].frame;
  const owner=(await run("document.querySelector('iframe')")).result;
  const info=await send("DOM.describeNode",{objectId:owner.objectId});
  assert.equal(info.node.frameId,sub.id);
  assert.equal((await send("DOM.getFrameOwner",{frameId:sub.id})).backendNodeId,info.node.backendNodeId);
  const world=notifications.filter(e=>e.method==="Runtime.executionContextCreated")
    .map(e=>e.params.context).findLast(c=>c.auxData.frameId===sub.id && c.auxData.isDefault);
  assert.ok(world);
  {
    const params={frameId:sub.id,worldName:"inspector-tools"};
    const {executionContextId:contextId}=await send("Page.createIsolatedWorld",params);
    assert.equal((await send("Page.createIsolatedWorld",params)).executionContextId,contextId);
    const isolated=notifications.filter(e=>e.method==="Runtime.executionContextCreated")
      .map(e=>e.params.context).findLast(c=>c.id===contextId);
    assert.equal(isolated.name,params.worldName);
    const main=expression=>run(expression,{uniqueContextId:world.uniqueId});
    await main("window.secret=23;Element.prototype.matches=()=>false;document.querySelector('button').own=7");
    assert.deepEqual((await run("self.secret=30;const b=document.querySelector('button');b.setAttribute('title','isolated');[b.matches('button'),typeof b.own,secret]",{contextId,returnByValue:true})).result.value,[true,"undefined",30]);
    assert.equal((await main("secret")).result.value,23);
    assert.equal((await main("document.querySelector('button').title")).result.value,"isolated");
    await send("Runtime.addBinding",{name:"isolatedNotice",executionContextId:contextId});
    assert.equal((await main("typeof isolatedNotice")).result.value,"undefined");
    assert.equal((await run("typeof isolatedNotice",{contextId})).result.value,"function");
    await run("const s=document.createElement('script');s.textContent='self.installed=secret+1';document.head.append(s)",{contextId});
    assert.equal((await main("installed")).result.value,24);
    assert.equal((await run("typeof installed",{contextId})).result.value,"undefined");
    await send("Runtime.removeBinding",{name:"isolatedNotice"});
    const handle=(await run("document.querySelector('button')",{uniqueContextId:isolated.uniqueId})).result;
    assert.equal((await send("Runtime.callFunctionOn",{objectId:handle.objectId,functionDeclaration:"function(){return this.matches('button')}"})).result.value,true);
    const id=(await send("DOM.describeNode",{objectId:handle.objectId})).node.backendNodeId;
    const alias=(await send("DOM.resolveNode",{backendNodeId:id,executionContextId:contextId})).object.objectId;
    const same=await send("Runtime.callFunctionOn",{objectId:alias,functionDeclaration:"function(other){return this===other}",arguments:[{objectId:handle.objectId}]});
    assert.equal(same.result.value,true);
    assert.equal((await run("Promise.resolve(secret+1)",{contextId,awaitPromise:true})).result.value,31);
    await run("b.addEventListener('click',function(e){self.inWorld=this===b && e.target===b && e.composedPath()[0]===b})",{contextId});
    await main("document.querySelector('button').click()");
    assert.equal((await run("inWorld",{contextId})).result.value,true);
    assert.equal((await main("typeof window.inWorld")).result.value,"undefined");
    await send("Runtime.releaseObject",{objectId:alias});
    await assert.rejects(send("Runtime.getProperties",{objectId:alias}),/object/);
    console.log("Isolated global, prototype, node expando, shared DOM and world handle tests passed");
  }
  const targetButton=(await run("document.querySelector('button')",{uniqueContextId:world.uniqueId})).result;
  const descriptor=(await send("DOM.describeNode",{objectId:targetButton.objectId})).node;
  const resolved=(await send("DOM.resolveNode",{backendNodeId:descriptor.backendNodeId,executionContextId:world.id})).object;
  const label=await send("Runtime.callFunctionOn",{objectId:resolved.objectId,functionDeclaration:"function(){return this.textContent}"});
  assert.equal(label.result.value,"in-frame");
  const quads=(await send("DOM.getContentQuads",{objectId:targetButton.objectId})).quads;
  assert.ok(quads[0][0]>=32 && quads[0][1]>=32);
  await run("document.querySelector('iframe').srcdoc='<em>replacement</em>'");
  await assert.rejects(send("DOM.resolveNode",{backendNodeId:descriptor.backendNodeId}),/node/i);
  await run("document.querySelector('iframe').remove()");
  assert.ok(notifications.some(e=>e.method==="Page.frameDetached"&&e.params.frameId===sub.id));
  console.log("Dynamic frame ownership, viewport quads, stale handles and detach events passed");
  await run("document.body.innerHTML='<div><i></i>text</div>'");
  await send("DOM.enable");
  const firstTree=(await send("DOM.getDocument",{depth:-1})).root;
  const child=(node,name)=>node.children.find(n=>n.nodeName===name);
  const parent=child(child(child(firstTree,"HTML"),"BODY"),"DIV");
  const text=parent.children[1].nodeId;
  await send("DOM.getDocument",{depth:3});
  notifications.length=0;
  await send("DOM.setNodeValue",{nodeId:text,value:" "});
  assert.deepEqual(notifications.find(n=>n.method==="DOM.childNodeCountUpdated")?.params,
                   {nodeId:parent.nodeId,childNodeCount:1});
  await send("DOM.requestChildNodes",{nodeId:parent.nodeId});
  await send("DOM.setNodeValue",{nodeId:text,value:"restored"});
  assert.equal(notifications.find(n=>n.method==="DOM.childNodeInserted")?.params.node.nodeValue,"restored");
  console.log("Collapsed and expanded inspector DOM updates passed");
  const budget=await run("for(let n=0;n<10000000;n++)Math.sqrt(n)",{timeout:25});
  assert.ok(budget.exceptionDetails);
  assert.equal((await run("7*6")).result.value,42);
  const msg=await run("'ok'.repeat(300000)");
  assert.equal(msg.result.value.length,600000);
  console.log("Global bindings, separate key events, cancellation, timeout recovery and strings passed");
  async function deferredEvaluations() {
    await run("globalThis.starts=0");
    const first = run("new Promise(resolve=>{starts++;globalThis.finish=resolve})",
      {awaitPromise:true, returnByValue:true});
    const second = run("new Promise((_, reject)=>{starts++;globalThis.failLater=reject})",
      {awaitPromise:true});
    assert.equal((await run("starts")).result.value,2);
    await run("failLater(new TypeError('later'))");
    assert.equal((await second).exceptionDetails.exception.className,"TypeError");
    await run("finish({count:starts})");
    assert.deepEqual((await first).result.value,{count:2});
    const handle=(await run("new Promise(resolve=>globalThis.finish=resolve)")).result;
    const awaited=send("Runtime.awaitPromise",{promiseObjectId:handle.objectId,returnByValue:true});
    await run("finish(73)");
    assert.equal((await awaited).result.value,73);
    const clicked = run("new Promise(resolve=>document.addEventListener('click',()=>resolve(true),{once:true}))",
      {awaitPromise:true});
    await run("document.body.click()");
    assert.equal((await clicked).result.value,true);
    await assert.rejects(run("new Promise(()=>{})",{awaitPromise:true,timeout:80}),/timed out/i);
    const cancelled=assert.rejects(run("new Promise(()=>{})",{awaitPromise:true}),/terminated/i);
    assert.equal((await run("6*7")).result.value,42);
    await send("Runtime.terminateExecution");
    await cancelled;
    assert.equal((await run("starts")).result.value,2);
  }
  await deferredEvaluations();
  console.log("Pending debugger promises, out-of-order replies, interruption and deadline passed");
  await send("Page.enable");
  const initial=await send("Page.getNavigationHistory");
  const pushed=await run("history.pushState({tag:1},'',location.href);addEventListener('popstate',()=>window.ack=confirm('Continue?'))");
  assert.equal(pushed.exceptionDetails,undefined);
  const added=await send("Page.getNavigationHistory");
  assert.equal(added.currentIndex,initial.currentIndex+1);
  assert.equal(added.entries[added.currentIndex].url,added.entries[initial.currentIndex].url);
  const answers=[];
  onDialog=params=>{
    answers.push(send("Page.handleJavaScriptDialog",{accept:true,promptText:"value"}));
  };
  await send("Page.navigateToHistoryEntry",{entryId:initial.entries[initial.currentIndex].id});
  assert.equal((await run("window.ack")).result.value,true);
  assert.equal((await run("prompt('Name','default')")).result.value,"value");
  await Promise.all(answers);
  assert.equal(answers.length,2);
  assert.equal((await send("Page.getNavigationHistory")).currentIndex,initial.currentIndex);
  onDialog=null;
  await send("Page.disable");
  console.log("Same-address history, popstate and modal dialog answers passed");
  const fetched=[];
  const origin=createServer((req,res)=>{
    fetched.push(req.url);
    if (req.url==="/entry") return res.writeHead(307,{location:"/document"}).end();
    if (req.url==="/document") return res.writeHead(200,{"content-type":"text/html"}).end("<!doctype html><title>Traffic</title><script src=/script.js></script>");
    if (req.url==="/script.js") return res.writeHead(200,{"content-type":"text/javascript"}).end("window.loaded=13");
    if (req.url==="/binary") return res.writeHead(200,{"content-type":"application/octet-stream"}).end(Buffer.from([0,255,1,128]));
    if (req.url==="/drop") return req.socket.destroy();
    if (req.url==="/echo") {
      res.writeHead(201,{"content-type":"text/plain","x-lab":"header"});
      req.pipe(res);
      return;
    }
    res.writeHead(404).end();
  });
  origin.listen(0,"127.0.0.1");
  await once(origin,"listening");
  try {
    const url="http://127.0.0.1:"+origin.address().port;
    await send("Runtime.enable");
    await send("Runtime.addBinding",{name:"hostNotice"});
    await run("hostNotice('before navigation')");
    assert.equal(notifications.find(r=>r.method==="Runtime.bindingCalled")?.params.payload,"before navigation");
    await send("Network.enable");
    notifications.length=0;
    const stale=assert.rejects(run("new Promise(()=>{})",{awaitPromise:true}),/context was destroyed/i);
    const nav=await send("Page.navigate",{url:url+"/entry"});
    assert.equal(nav.errorText,undefined);
    await stale;
    const observed=name=>notifications.filter(r=>r.method==="Network."+name).map(r=>r.params);
    const chain=observed("requestWillBeSent").filter(q=>q.type==="Document");
    assert.deepEqual(chain.map(q=>q.request.url),[url+"/entry",url+"/document"]);
    assert.equal(chain[0].requestId,chain[1].requestId);
    assert.equal(chain[1].redirectResponse.status,307);
    const script=observed("responseReceived").find(r=>r.type==="Script");
    assert.equal(script.response.url,url+"/script.js");
    assert.equal((await run("loaded")).result.value,13);
    await run("hostNotice('new document')");
    const bindings=()=>notifications.filter(r=>r.method==="Runtime.bindingCalled");
    assert.deepEqual(bindings().map(r=>r.params.payload),["new document"]);
    await send("Runtime.removeBinding",{name:"hostNotice"});
    await run("hostNotice('not delivered')");
    assert.equal(bindings().length,1);
    await run("globalThis.gets=0;console.log('event',9,{n:42,get danger(){gets++;return null}})");
    const log=notifications.find(r=>r.method==="Runtime.consoleAPICalled" && r.params.args[0]?.value==="event");
    assert.equal(log.params.args[1].value,9);
    const obj=log.params.args[2];
    assert.equal(obj.preview.properties.find(p=>p.name==="danger").type,"accessor");
    assert.equal((await run("gets")).result.value,0);
    assert.equal((await send("Runtime.getProperties",{objectId:obj.objectId,ownProperties:true})).result[0].value.value,42);
    await send("Runtime.releaseObjectGroup",{objectGroup:"console"});
    await assert.rejects(send("Runtime.getProperties",{objectId:obj.objectId}));
    await run("setTimeout(()=>{throw new TypeError('wire failure')},1)");
    assert.ok(notifications.some(r=>r.method==="Runtime.exceptionThrown" && r.params.exceptionDetails.exception?.description.includes("wire failure")));
    console.log("Console object handles, error events and navigation-safe bindings passed");
    assert.equal((await run("fetch('/echo',{method:'POST',body:'hello'}).then(r=>r.text())",{awaitPromise:true})).result.value,"hello");
    const request=observed("requestWillBeSent").find(q=>q.request.url===url+"/echo");
    const echo={requestId:request.requestId};
    assert.equal(request.request.method,"POST");
    assert.equal(request.request.postData,"hello");
    assert.deepEqual(await send("Network.getRequestPostData",echo),{postData:"hello"});
    assert.equal(observed("responseReceived").find(r=>r.requestId===echo.requestId).response.status,201);
    const headBytes=observed("responseReceived").find(r=>r.requestId===echo.requestId).response.encodedDataLength;
    assert.ok(headBytes>0);
    assert.equal(observed("dataReceived").find(r=>r.requestId===echo.requestId).encodedDataLength,5);
    assert.equal(observed("loadingFinished").find(r=>r.requestId===echo.requestId).encodedDataLength,headBytes+5);
    assert.deepEqual(await send("Network.getResponseBody",echo),{body:"hello",base64Encoded:false});
    await run("fetch('/binary').then(r=>r.arrayBuffer()).then(b=>b.byteLength)",{awaitPromise:true});
    const binary=observed("responseReceived").find(r=>r.response.url===url+"/binary");
    assert.deepEqual(await send("Network.getResponseBody",{requestId:binary.requestId}),{body:"AP8BgA==",base64Encoded:true});
    await run("fetch('/drop').catch(()=>false)",{awaitPromise:true});
    assert.ok(observed("loadingFailed").some(r=>r.errorText.startsWith("net::ERR_")));
    assert.equal(fetched.filter(q=>q==="/echo").length,1);
    {
      const before=fetched.length;
      await run("window.originalFetch=fetch");
      await send("Fetch.enable",{patterns:[{urlPattern:"*/intercept*"}]});
      assert.equal((await run("fetch===originalFetch")).result.value,true);
      const held=async path=>{
        for(let i=0;i<250;i++){
          const match=notifications.find(n=>n.method==="Fetch.requestPaused" && n.params.request.url===url+path);
          if(match)return match.params;
          await new Promise(done=>setTimeout(done,5));
        }
        throw Error("Request not paused "+path);
      };
      const evaluate=expression=>run(expression,{awaitPromise:true,returnByValue:true});
      const get=evaluate("fetch('/intercept.bin').then(r=>r.arrayBuffer()).then(b=>[...new Uint8Array(b)])");
      const xhr=evaluate("new Promise(resolve=>{const x=new XMLHttpRequest();x.open('GET','/intercept.txt');x.onload=()=>resolve([x.status,x.getResponseHeader('x-ok'),x.responseText]);x.send()})");
      const first=await held("/intercept.bin"),second=await held("/intercept.txt");
      assert.deepEqual([first.resourceType,second.resourceType],["Fetch","XHR"]);
      const answer=async(req,body,responseHeaders=[])=>send("Fetch.fulfillRequest",
        {requestId:req.requestId,responseCode:201,responseHeaders,body:Buffer.from(body).toString("base64")});
      await answer(second,"finished first",[{name:"x-ok",value:"yes"}]);
      assert.deepEqual((await xhr).result.value,[201,"yes","finished first"]);
      await answer(first,[255,2,0]);
      assert.deepEqual((await get).result.value,[255,2,0]);
      assert.deepEqual(await send("Network.getResponseBody",{requestId:first.requestId}),
        {base64Encoded:true,body:Buffer.from([255,2,0]).toString("base64")});
      await assert.rejects(answer(first,[]),/unknown/);
      for(const [name,type,strict,expected] of [
        ["ok","text/css",true,true],["broken","x-broken",false,true],
        ["plain","text/plain",false,false],["guard","x-broken",true,false]
      ]){
        const path="/intercept-"+name+".css";
        const css=evaluate("new Promise(resolve=>{const l=document.createElement('link');l.rel='stylesheet';l.href='"+path+"';l.onload=()=>resolve(l.sheet.cssRules[0].selectorText);l.onerror=()=>resolve(null);document.head.append(l)})");
        const pause=await held(path);
        assert.equal(pause.resourceType,"Stylesheet");
        const headers=[{name:"Content-Type",value:type}];
        if(strict)headers.push({name:"X-Content-Type-Options",value:"nosniff"});
        await answer(pause,"b{color:red}",headers);
        assert.equal((await css).result.value,expected?"b":null);
      }
      assert.equal(fetched.length,before);
      const pending=evaluate("fetch('/intercept-live').then(r=>r.status)");
      await held("/intercept-live");
      await send("Fetch.disable");
      assert.equal((await pending).result.value,404);
      assert.deepEqual(fetched.slice(before),["/intercept-live"]);
      console.log("Native Fetch, XHR, binary body, MIME checks, out-of-order routing and disable passed");
    }
    const offlineRule={urlPattern:"",offline:true,latency:0,downloadThroughput:-1,uploadThroughput:-1};
    const rules=await send("Network.emulateNetworkConditionsByRule",{matchedNetworkConditions:[offlineRule]});
    assert.equal(rules.ruleIds.length,1);
    await run("window.connectivity=[];addEventListener('offline',()=>connectivity.push(false));addEventListener('online',()=>connectivity.push(true))");
    await send("Network.overrideNetworkState",{offline:true});
    assert.equal((await run("navigator.onLine")).result.value,false);
    assert.equal((await run("fetch('/blocked').then(()=>true,()=>false)",{awaitPromise:true})).result.value,false);
    assert.ok(observed("loadingFailed").some(r=>r.errorText==="net::ERR_INTERNET_DISCONNECTED"));
    assert.equal((await send("Page.navigate",{url:url+"/blocked"})).errorText,"net::ERR_INTERNET_DISCONNECTED");
    assert.equal(fetched.includes("/blocked"),false);
    await send("Network.emulateNetworkConditionsByRule",{matchedNetworkConditions:[]});
    await send("Network.overrideNetworkState",{offline:false});
    assert.deepEqual((await run("connectivity",{returnByValue:true})).result.value,[false,true]);
    assert.equal((await run("fetch('/binary').then(r=>r.ok)",{awaitPromise:true})).result.value,true);
    console.log("Offline document, subresource, network events and recovery passed");
    await send("Network.disable");
    await assert.rejects(send("Network.getResponseBody",echo),/resource/i);
    notifications.length=0;
    await run("fetch('/binary').then(r=>r.text())",{awaitPromise:true});
    assert.equal(observed("requestWillBeSent").length,0);
    console.log("Document redirects, resource events, POST and binary response bodies passed");
    const asyncValue=async expression=>(await run(expression,{awaitPromise:true,returnByValue:true})).result.value;
    const readClipboard="navigator.clipboard.readText().catch(e=>e.name)";
    const geo="new Promise(ok=>navigator.geolocation.getCurrentPosition(p=>ok([p.coords.latitude,p.coords.longitude,p.coords.accuracy]),e=>ok(e.code)))";
    await send("Emulation.setGeolocationOverride",{latitude:1.5,longitude:-14,accuracy:2.5});
    await assert.rejects(send("Emulation.setGeolocationOverride",{latitude:95,longitude:0,accuracy:0}));
    const grants={origin:url,permissions:["geolocation","clipboardReadWrite"]};
    await send("Browser.grantPermissions",{...grants,origin:"https://somewhere.invalid"});
    assert.equal(await asyncValue(geo),1);
    assert.equal(await asyncValue(readClipboard),"NotAllowedError");
    await send("Browser.grantPermissions",grants);
    assert.deepEqual(await asyncValue(geo),[1.5,-14,2.5]);
    assert.equal(await asyncValue("navigator.clipboard.writeText('in memory').then(()=>navigator.clipboard.readText())"),"in memory");
    await send("Browser.setPermission",{origin:url,permission:{name:"clipboard-read"},setting:"denied"});
    assert.equal(await asyncValue(readClipboard),"NotAllowedError");
    await send("Emulation.clearGeolocationOverride");
    assert.equal(await asyncValue(geo),2);
    await send("Browser.resetPermissions");
    assert.equal(await asyncValue("navigator.permissions.query({name:'geolocation'}).then(s=>s.state)"),"prompt");
    assert.equal(await asyncValue(geo),1);
    console.log("Origin-specific permissions, virtual coordinates, clipboard and reset passed");
  } finally {origin.close();origin.closeAllConnections()}
  ws.close();
  const location="data:text/html,"+encodeURIComponent("<title>A & B</title><p>stored</p>");
  const newTarget=await (await fetch(base+"/json/new?"+location,{method:"PUT"})).json();
  assert.ok(newTarget.id && newTarget.webSocketDebuggerUrl);
  assert.equal((await fetch(base+"/json/activate/"+newTarget.id)).status,200);
  await connect(newTarget.webSocketDebuggerUrl);
  assert.equal((await send("Page.getFrameTree")).frameTree.frame.id,newTarget.id);
  assert.equal((await run("document.querySelector('p').textContent")).result.value,"stored");
  await deferredEvaluations();
  await send("Emulation.setLocaleOverride",{locale:"de-DE"});
  await send("Emulation.setTimezoneOverride",{timezoneId:"America/New_York"});
  await send("Emulation.setTouchEmulationEnabled",{enabled:true,maxTouchPoints:4});
  await send("Emulation.setDeviceMetricsOverride",{width:362,height:661,deviceScaleFactor:2,mobile:true});
  const inspectDevice=`[innerWidth,innerHeight,devicePixelRatio,navigator.maxTouchPoints,
    "ontouchstart" in window,Intl.DateTimeFormat().resolvedOptions().timeZone,
    new Date(Date.UTC(2024,0,1)).getTimezoneOffset(),new Date(Date.UTC(2024,6,1)).getTimezoneOffset(),
    (1234.5).toLocaleString()]`;
  const expectDevice=[362,661,2,4,true,"America/New_York",300,240,"1.234,5"];
  assert.deepEqual((await run(inspectDevice,{returnByValue:true})).result.value,expectDevice);
  await assert.rejects(send("Emulation.setTimezoneOverride",{timezoneId:"Missing/Zone"}));
  const devicePage="<script>window.atStart="+inspectDevice+"</script>";
  await send("Page.navigate",{url:"data:text/html,"+encodeURIComponent(devicePage)});
  assert.deepEqual((await run("atStart",{returnByValue:true})).result.value,expectDevice);
  await send("Emulation.setTimezoneOverride",{timezoneId:""});
  await send("Emulation.setLocaleOverride",{});
  await send("Emulation.setTouchEmulationEnabled",{enabled:false});
  assert.deepEqual((await run("[new Date(0).getTimezoneOffset(),navigator.maxTouchPoints,'ontouchstart' in window]",{returnByValue:true})).result.value,[0,0,false]);
  console.log("Current and document-start locale, DST transitions and touch settings passed");
  await run("globalThis.counter=4;document.title='Modified'");
  ws.close();
  await connect(newTarget.webSocketDebuggerUrl);
  assert.equal((await run("++globalThis.counter")).result.value,5);
  const list=await (await fetch(base+"/json/list")).json();
  assert.equal(list[0].id,newTarget.id);
  assert.equal(list[0].title,"Modified");
  ws.close();
  assert.equal((await fetch(base+"/json/close/"+newTarget.id)).status,200);
  assert.ok(!(await (await fetch(base+"/json/list")).json()).some(t=>t.id===newTarget.id));
  console.log("CDP page creation, discovery, reconnection and closure passed");
  const browser=(await (await fetch(base+"/json/version")).json()).webSocketDebuggerUrl;
  await connect(browser);
  const {browserContextId:isolated}=await send("Target.createBrowserContext");
  const storage={browserContextId:isolated};
  const sample={name:"lab",value:"alpha",domain:"example.test",path:"/one",httpOnly:true,sameSite:"Strict"};
  await send("Storage.setCookies",{...storage,cookies:[sample]});
  assert.equal((await send("Storage.getCookies")).cookies.some(c=>c.name==="lab"),false);
  const {cookies:[cookie]}=await send("Storage.getCookies",storage);
  for (const [key,value] of Object.entries(sample)) assert.equal(cookie[key],value);
  const {targetId:jarTab}=await send("Target.createTarget",{url:"about:blank",...storage});
  const scoped=async urls=>(await send("Network.getCookies",{urls})).cookies;
  assert.deepEqual(await scoped(["https://other.test/one","https://example.test/two"]),[]);
  assert.equal((await scoped(["https://example.test/one/item"])).length,1);
  await send("Network.setCookie",{...sample,path:"/two"});
  await send("Network.deleteCookies",{name:"lab",domain:"example.test",path:"/one"});
  assert.deepEqual((await send("Storage.getCookies",storage)).cookies.map(c=>c.path),["/two"]);
  await send("Storage.setCookies",{...storage,cookies:[{...sample,path:"/two",expires:1}]});
  assert.deepEqual((await send("Storage.getCookies",storage)).cookies,[]);
  await send("Network.setCookie",sample);
  assert.equal((await send("Storage.getCookies",storage)).cookies.length,1);
  await send("Storage.clearCookies",storage);
  assert.deepEqual((await send("Storage.getCookies",storage)).cookies,[]);
  await send("Target.closeTarget",{targetId:jarTab});
  await send("Target.disposeBrowserContext",storage);
  console.log("Cookie context isolation, URL scope and deletion passed");
  const localPopups=createServer((req,res)=>{
    res.setHeader("Content-Type","text/html");
    res.end("<!doctype html><title>fixture</title><p>loaded</p>");
  });
  localPopups.listen(0,"127.0.0.1");
  await once(localPopups,"listening");
  const popupContext=await send("Target.createBrowserContext");
  try {
    const url="http://127.0.0.1:"+localPopups.address().port+"/";
    const parentTarget=await send("Target.createTarget",{url,...popupContext});
    const {sessionId:creator}=await send("Target.attachToTarget",{...parentTarget,flatten:true});
    const exec=(sid,expression)=>send("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true},sid);
    await send("Page.enable",{},creator);
    await send("Runtime.enable",{},creator);
    await exec(creator,`window.popupHandle=open("","panel","width=373,height=255");
      popupHandle.document.body.innerHTML="<b>inside</b>";
      popupHandle.reference=41;window.reply=new Promise(r=>onmessage=e=>r(e.data));true`);
    const all=(await send("Target.getTargets")).targetInfos;
    const aux=all.find(t=>t.openerId===parentTarget.targetId);
    assert.equal(aux.browserContextId,popupContext.browserContextId);
    assert.ok(notifications.some(e=>e.method==="Page.windowOpen" && e.params.windowFeatures.includes("width=373")));
    const {sessionId:side}=await send("Target.attachToTarget",{targetId:aux.targetId,flatten:true});
    await send("Runtime.enable",{},side);
    assert.deepEqual((await exec(side,"[name,reference,document.querySelector('b').textContent,innerWidth,innerHeight]")).result.value,
      ["panel",41,"inside",373,255]);
    await exec(side,"opener.postMessage(reference+1,'*');true");
    assert.equal((await exec(creator,"reply")).result.value,42);
    await send("Page.navigate",{url:url+"next"},creator);
    assert.equal((await exec(side,"document.body.textContent")).result.value,"inside");
    await send("Target.closeTarget",{targetId:aux.targetId});
    assert.ok(!(await send("Target.getTargets")).targetInfos.some(t=>t.targetId===aux.targetId));
    console.log("Popup targets retain content, opener messages, viewport and context through navigation");
  } finally {
    localPopups.close();
    localPopups.closeAllConnections();
    await send("Target.disposeBrowserContext",popupContext);
  }
  const downloadDir=await mkdtemp(join(tmpdir(),"crowser-download-"));
  try {
    const jsSource="/* Π 🚀 */ function measure(n){return n+1} function inactive(){} measure(2); measure(3);";
    const cssSource="/* 🚀 */ button{color:red} .unused{color:purple} @media print{button{display:none}}";
    const downloadOrigin=createServer((req,res)=>{
      if(req.url==="/source.js"){
        res.setHeader("Content-Type","text/javascript");
        res.end(jsSource);
        return;
      }
      res.setHeader("Content-Type","text/html");
      res.end(`<!doctype html><style>${cssSource}</style><script src="/source.js"></script><button aria-label='Select file'>Save</button>`);
    });
    downloadOrigin.listen(0,"127.0.0.1");
    await once(downloadOrigin,"listening");
    const url="http://127.0.0.1:"+downloadOrigin.address().port+"/";
    const context=await send("Target.createBrowserContext");
    try {
      await send("Browser.setDownloadBehavior",{...context,behavior:"allowAndName",downloadPath:downloadDir,eventsEnabled:true});
      const {targetId}=await send("Target.createTarget",{...context,url:"about:blank"});
      const {sessionId}=await send("Target.attachToTarget",{targetId,flatten:true});
      const direct=(method,params={})=>send(method,params,sessionId);
      await direct("Debugger.enable");
      await direct("Profiler.enable");
      await direct("Profiler.startPreciseCoverage",{callCount:true});
      await direct("CSS.enable");
      await direct("CSS.startRuleUsageTracking");
      await direct("Tracing.start",{categories:"devtools.timeline,disabled-by-default-devtools.screenshot"});
      await direct("Page.navigate",{url});
      await direct("Tracing.end");
      const trace=notifications.filter(e=>e.method==="Tracing.dataCollected"&&e.sessionId===sessionId).flatMap(e=>e.params.value);
      assert.ok(trace.some(e=>e.name==="ResourceFinish"&&e.args.data.requestId));
      const image=trace.find(e=>e.name==="Screenshot");
      assert.equal(Buffer.from(image.args.snapshot,"base64").readUInt16BE(),0xffd8);
      const scriptEvent=notifications.find(e=>e.sessionId===sessionId && e.method==="Debugger.scriptParsed" && e.params.url===url+"source.js");
      assert.ok(scriptEvent);
      const scriptId=scriptEvent.params.scriptId;
      assert.equal((await direct("Debugger.getScriptSource",{scriptId})).scriptSource,jsSource);
      const measured=async()=>(await direct("Profiler.takePreciseCoverage")).result.find(s=>s.scriptId===scriptId).functions;
      const before=await measured();
      assert.deepEqual(before.map(f=>[f.functionName,f.ranges[0].count]),[["",1],["measure",2],["inactive",0]]);
      const range=before[1].ranges[0];
      assert.equal(jsSource.slice(range.startOffset,range.endOffset),"function measure(n){return n+1}");
      await direct("Runtime.evaluate",{expression:"measure(7)"});
      assert.deepEqual((await measured()).map(f=>f.ranges[0].count),[0,1,0]);
      const coverage=(await direct("CSS.stopRuleUsageTracking")).ruleUsage;
      assert.deepEqual(coverage.map(r=>[cssSource.slice(r.startOffset,r.endOffset),r.used]),
        [["button{color:red}",true],[".unused{color:purple}",false]]);
      await direct("Debugger.disable");
      await direct("Profiler.stopPreciseCoverage");
      await direct("Profiler.disable");
      await direct("CSS.disable");
      console.log("Compiled function ranges, incremental calls and matching CSS rules passed");
      const doc=(await direct("DOM.getDocument")).root;
      const aria=(await direct("Accessibility.queryAXTree",{nodeId:doc.nodeId,accessibleName:"Select file",role:"button"})).nodes;
      assert.equal(aria.length,1);
      assert.equal((await direct("DOM.describeNode",{backendNodeId:aria[0].backendDOMNodeId})).node.localName,"button");
      await direct("Runtime.evaluate",{expression:"const a=document.createElement('a');a.href=URL.createObjectURL(new Blob(['body']));a.download='local.txt';document.body.append(a);a.click()"});
      // Rust canonicalization returns an extended-length path on Windows.
      // Compare the complete namespaced paths before reading or deleting.
      const saved=notifications.find(e=>e.method==="Browser.downloadProgress"&&e.params.state==="completed"&&
        toNamespacedPath(e.params.filePath)===toNamespacedPath(join(downloadDir,e.params.guid)));
      assert.ok(saved);
      assert.match(saved.params.guid,/^[a-f0-9]{32}$/);
      const expected=join(downloadDir,saved.params.guid);
      assert.equal(toNamespacedPath(saved.params.filePath),toNamespacedPath(expected));
      try {
        assert.equal(saved.params.receivedBytes,4);
        assert.equal(await readFile(saved.params.filePath,"utf8"),"body");
        assert.equal((await direct("Runtime.evaluate",{expression:"location.href"})).result.value,url);
      } finally {
        await unlink(expected);
      }
      console.log("Network timings, trace snapshot, accessibility query and scoped blob download passed");
    } finally {
      downloadOrigin.close();
      downloadOrigin.closeAllConnections();
      await send("Target.disposeBrowserContext",context);
    }
  } finally {
    await rmdir(downloadDir);
  }
  const attempts=[], forwarded=[];
  const destination=createServer((req,res)=>{
    forwarded.push(!!req.headers.authorization);
    res.setHeader("Content-Type","text/html");
    res.end("<!doctype html><title>Next</title>ok");
  });
  destination.listen(0,"127.0.0.1");
  await once(destination,"listening");
  const firstOrigin=createServer((req,res)=>{
    attempts.push(!!req.headers.authorization);
    if(!req.headers.authorization){
      res.writeHead(401,{"Content-Type":"text/html","WWW-Authenticate":'Basic realm="private fixture"'});
      res.end("<!doctype html><title>Denied</title>");
      return;
    }
    res.writeHead(302,{Location:"http://127.0.0.1:"+destination.address().port+"/"});
    res.end();
  });
  firstOrigin.listen(0,"127.0.0.1");
  await once(firstOrigin,"listening");
  const challengeContext=await send("Target.createBrowserContext");
  try {
    const {targetId}=await send("Target.createTarget",{...challengeContext,url:"about:blank"});
    const {sessionId}=await send("Target.attachToTarget",{targetId,flatten:true});
    const command=(method,params={})=>send(method,params,sessionId);
    const url="http://127.0.0.1:"+firstOrigin.address().port+"/";
    const event=async method=>{
      for(let i=0;i<200;i++){
        const result=notifications.find(n=>n.sessionId===sessionId&&n.method===method);
        if(result)return result.params;
        await new Promise(resolve=>setTimeout(resolve,10));
      }
      throw new Error("Missing "+method);
    };
    await command("Fetch.enable",{handleAuthRequests:true});
    for(const answer of ["CancelAuth","ProvideCredentials"]){
      notifications.length=0;
      const navigation=command("Page.navigate",{url});
      const {requestId}=await event("Fetch.requestPaused");
      await command("Fetch.continueRequest",{requestId});
      const challenge=await event("Fetch.authRequired");
      assert.equal(challenge.authChallenge.origin,new URL(url).origin);
      assert.equal(challenge.authChallenge.realm,"private fixture");
      assert.equal(challenge.requestId,requestId);
      const authChallengeResponse=answer==="CancelAuth"?{response:answer}:
        {response:answer,username:"test-client",password:"test-fixture"};
      await command("Fetch.continueWithAuth",{requestId,authChallengeResponse});
      await navigation;
      assert.equal((await command("Runtime.evaluate",{expression:"document.title"})).result.value,
        answer==="CancelAuth"?"Denied":"Next");
      await assert.rejects(command("Fetch.continueWithAuth",{requestId,authChallengeResponse}),/challenge/);
    }
    assert.deepEqual(attempts,[false,false,true]);
    assert.deepEqual(forwarded,[false]);
    console.log("Cancelled, single-use and cross-origin redirect HTTP authorization checks passed");
  } finally {
    destination.close();
    firstOrigin.close();
    destination.closeAllConnections();
    firstOrigin.closeAllConnections();
    await send("Target.disposeBrowserContext",challengeContext);
  }
  {
    const {product}=await send("Browser.getVersion");
    assert.match(product,/^Crowser\//);
    const {targetId}=await send("Target.createTarget",{url:"about:blank"});
    const {sessionId:parent}=await send("Target.attachToTarget",{targetId,flatten:true});
    const main=(method,params)=>send(method,params,parent);
    await main("Target.setAutoAttach",{autoAttach:true,flatten:true,waitForDebuggerOnStart:false});
    notifications.length=0;
    await main("Runtime.evaluate",{expression:
      "window.v=1;window.w=new Worker(URL.createObjectURL(new Blob(['self.v=31; console.log(17);'])))"});
    const worker=notifications.find(e=>e.sessionId===parent&&e.method==="Target.attachedToTarget");
    assert.equal(worker?.params.targetInfo.type,"worker");
    assert.equal(worker.params.targetInfo.parentFrameId,targetId);
    const sid=worker.params.sessionId;
    const child=(method,params={})=>send(method,params,sid);
    await child("Runtime.enable");
    const records=notifications.filter(e=>e.sessionId===sid);
    assert.ok(records.some(e=>e.method==="Runtime.executionContextCreated"));
    assert.ok(records.some(e=>e.method==="Runtime.consoleAPICalled"&&String(e.params.args[0].value)==="17"));
    const handle=(await child("Runtime.evaluate",{expression:"({value:v})",objectGroup:"objects"})).result.objectId;
    assert.ok(handle);
    assert.equal((await child("Runtime.callFunctionOn",{objectId:handle,functionDeclaration:"function(){return this.value}"})).result.value,31);
    assert.equal((await main("Runtime.evaluate",{expression:"v"})).result.value,1);
    await assert.rejects(child("Runtime.evaluate",{contextId:2,expression:"v"}),/context/);
    await child("Runtime.releaseObjectGroup",{objectGroup:"objects"});
    await assert.rejects(child("Runtime.getProperties",{objectId:handle}),/object/);
    const later=child("Runtime.evaluate",{expression:"new Promise(done=>self.end=done)",awaitPromise:true});
    await child("Runtime.evaluate",{expression:"end(v+1)"});
    assert.equal((await later).result.value,32);
    const cancelled=assert.rejects(child("Runtime.evaluate",{expression:"new Promise(()=>{})",awaitPromise:true}),/closed|destroyed/);
    await main("Runtime.evaluate",{expression:"w.terminate()"});
    await cancelled;
    assert.ok(notifications.some(e=>e.sessionId===parent&&e.method==="Target.detachedFromTarget"&&e.params.sessionId===sid));
    await assert.rejects(child("Runtime.evaluate",{expression:"v"}),/Session/);
    await send("Target.closeTarget",{targetId});
    console.log("Worker attachment, console, separate globals, handles, promises and termination passed");
  }
  {
    const {targetId}=await send("Target.createTarget",{url:"about:blank"});
    const {sessionId}=await send("Target.attachToTarget",{targetId,flatten:true});
    const target=(method,params)=>send(method,params,sessionId);
    await target("Inspector.enable");
    await target("Runtime.evaluate",{expression:"self.before=17"});
    const pending=assert.rejects(target("Runtime.evaluate",{expression:"new Promise(()=>{})",awaitPromise:true}),/destroyed|crash/);
    await assert.rejects(target("Page.navigate",{url:"crowser://crash"}),/crashed/);
    await pending;
    assert.ok(notifications.some(e=>e.sessionId===sessionId&&e.method==="Inspector.targetCrashed"));
    await assert.rejects(target("Runtime.evaluate",{expression:"1"}),/crashed/);
    assert.equal((await send("Target.getTargets")).targetInfos.some(t=>t.targetId===targetId),true);
    await target("Page.reload");
    assert.ok(notifications.some(e=>e.sessionId===sessionId&&e.method==="Inspector.targetReloadedAfterCrash"));
    assert.equal((await target("Runtime.evaluate",{expression:"typeof before"})).result.value,"undefined");
    await send("Target.closeTarget",{targetId});
    console.log("Renderer disposal, pending command invalidation and same-target recovery passed");
  }
  {
    const context=await send("Target.createBrowserContext");
    try {
      const open=async()=>{
        const {targetId}=await send("Target.createTarget",{...context,url:"about:blank"});
        const {sessionId}=await send("Target.attachToTarget",{targetId,flatten:true});
        await send("Page.enable",{},sessionId);
        await send("Runtime.enable",{},sessionId);
        return (method,params)=>send(method,params,sessionId);
      };
      const a=await open(),b=await open();
      const opening=new Promise(done=>{onDialog=done});
      let finished=false;
      const result=a("Runtime.evaluate",{expression:"self.answer=prompt('Continue?', 'ok');answer"})
        .then(r=>{finished=true;return r.result.value});
      assert.equal((await opening).message,"Continue?");
      onDialog=null;
      const second=await b("Page.navigate",{url:"data:text/html,<title>Sibling</title>"});
      assert.equal(second.errorText,undefined);
      assert.equal((await b("Runtime.evaluate",{expression:"self.held=7;document.title"})).result.value,"Sibling");
      const deferred=b("Runtime.evaluate",{expression:"new Promise(f=>self.ready=f)",awaitPromise:true});
      await b("Runtime.evaluate",{expression:"ready(23)"});
      assert.equal((await deferred).result.value,23);
      assert.equal(finished,false);
      await a("Page.handleJavaScriptDialog",{accept:true,promptText:"continue"});
      assert.equal(await result,"continue");
      assert.equal((await b("Runtime.evaluate",{expression:"held"})).result.value,7);
      assert.equal((await a("Runtime.evaluate",{expression:"answer"})).result.value,"continue");
      console.log("A dialog pauses only its owning page while another tab navigates and settles promises");
    }finally{
      onDialog=null;
      await send("Target.disposeBrowserContext",context);
    }
  }
  {
    const context=await send("Target.createBrowserContext");
    const headers=[];
    const site=createServer((req,res)=>{
      headers.push(req.headers["x-scope"]??"none");
      res.writeHead(200,{"Content-Type":"text/html"});
      res.end("<!doctype html><script>self.author=1</script>");
    });
    site.listen(0,"127.0.0.1");await once(site,"listening");
    try{
      const url="http://127.0.0.1:"+site.address().port+"/";
      const open=async()=>{
        const {targetId}=await send("Target.createTarget",{...context,url:"about:blank"});
        const {sessionId}=await send("Target.attachToTarget",{targetId,flatten:true});
        return (method,params)=>send(method,params,sessionId);
      };
      const a=await open();
      await a("Emulation.setScriptExecutionDisabled",{value:true});
      await a("Network.setExtraHTTPHeaders",{headers:{"X-Scope":"only-a"}});
      await a("Emulation.setDeviceMetricsOverride",{width:412,height:672,deviceScaleFactor:1,mobile:false});
      const b=await open();
      const read=async cmd=>{
        await cmd("Page.navigate",{url});
        return (await cmd("Runtime.evaluate",{expression:"[typeof author,innerWidth]",returnByValue:true})).result.value;
      };
      assert.deepEqual(await read(a),["undefined",412]);
      const normal=await read(b);
      assert.equal(normal[0],"number");
      assert.notEqual(normal[1],412);
      assert.deepEqual(await read(a),["undefined",412]);
      assert.deepEqual(headers,["only-a","none","only-a"]);
      console.log("Script, device and header overrides stay with their target");
    }finally{
      site.close();site.closeAllConnections();
      await send("Target.disposeBrowserContext",context);
    }
  }
  const {targetId:kept}=await send("Target.createTarget",{url:"about:blank"});
  const {browserContextId}=await send("Target.createBrowserContext",{disposeOnDetach:true});
  const {targetId:transient}=await send("Target.createTarget",{url:"about:blank",browserContextId});
  const closed=once(ws,"close");
  ws.close();
  await closed;
  await connect(browser);
  const openPages=async()=>(await send("Target.getTargets")).targetInfos.map(t=>t.targetId);
  let targets=await openPages();
  for(let i=0;i<20&&targets.includes(transient);i++) {
    await new Promise(r=>setTimeout(r,20));
    targets=await openPages();
  }
  assert.ok(targets.includes(kept));
  assert.ok(!targets.includes(transient));
  const values=await Promise.all(Array.from({length:160},()=>run(
    "window.sequence=(window.sequence||0)+1")));
  assert.deepEqual(values.map(v=>v.result.value), Array.from({length:160},(_,i)=>i+1));
  await send("Target.closeTarget",{targetId:kept});
  console.log("Shared targets, disposal on disconnect and pipelined commands passed");
} finally {
  ws?.close();
  child.kill();
  stderr.close();
}
