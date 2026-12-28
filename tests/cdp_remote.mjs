// Test descriptor inspection and JS handle lifetimes directly on the CDP wire.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {createServer} from "node:http";
import {once} from "node:events";
import {resolve} from "node:path";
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
  function send(method,params={}){
    return new Promise((resolve,reject)=>{
      const id=++seq;
      const timer=setTimeout(()=>reject(new Error("Timed out on "+method)),6000);
      pending.set(id,r=>{
        clearTimeout(timer);
        if(r.error)reject(new Error(r.error.message));
        else resolve(r.result);
      });
      ws.send(JSON.stringify({id,method,params}));
    });
  }
  const run=async (expression,extra={})=>send("Runtime.evaluate",{expression,...extra});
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
    await send("Network.disable");
    await assert.rejects(send("Network.getResponseBody",echo),/resource/i);
    notifications.length=0;
    await run("fetch('/binary').then(r=>r.text())",{awaitPromise:true});
    assert.equal(observed("requestWillBeSent").length,0);
    console.log("Document redirects, resource events, POST and binary response bodies passed");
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
