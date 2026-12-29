// Run from a directory with the client packages installed (see README).
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {createServer} from 'node:http';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {resolve} from 'node:path';
import {createInterface} from 'node:readline';
const require = createRequire(resolve('package.json'));
const bin = resolve(process.argv[2]);
const mode = process.argv[3] || 'all';
const fixture = createServer((req, res) => {
  res.setHeader('Content-Type', 'text/html;charset=utf-8');
  res.end('<!doctype html><title>Menu</title><body><h1>Tea</h1><button id="go" onclick="document.querySelector(\'h1\').textContent=\'Done\'">Go</button><script>document.title+="!"</script></body>');
});
const {WebSocketServer} = require("ws");
const echo = new WebSocketServer({server:fixture,path:"/echo"});
echo.on("connection", socket => socket.on("message", (payload,binary) => {
  setTimeout(()=>{if(socket.readyState===1) socket.send(payload,{binary});},75);
}));
fixture.listen(0, '127.0.0.1');
await once(fixture, 'listening');
const url = 'http://127.0.0.1:' + fixture.address().port;
async function server(option, test) {
  const child = spawn(bin, ['serve',option,'--port','0','--allow-private-networks',...(process.env.TRACE?['--trace']:[])], {stdio:['ignore','ignore','pipe']});
  const lines = createInterface({input:child.stderr});
  if (process.env.TRACE) lines.on('line', line => console.error(line));
  try {
    const [ready] = await once(lines,'line');
    const endpoint = ready.match(/http:\/\/[^ ]+/)[0];
    await test(endpoint);
  } finally {
    child.kill();
    lines.close();
  }
}
async function browserTest(name) {
  await server('--cdp', async endpoint=>{
    const browser = name==='playwright'
      ? await require('playwright-core').chromium.connectOverCDP(endpoint,{timeout:10000})
      : await require('puppeteer-core').connect({browserURL:endpoint,protocolTimeout:10000});
    try {
      const page = await browser.newPage();
      page.setDefaultTimeout(8000);
      await page.goto(url,{waitUntil:'load',timeout:8000});
      assert.equal(await page.title(),'Menu!');
      assert.equal(await page.evaluate(()=>document.querySelector('h1').textContent),'Tea');
      const png=await page.screenshot();
      assert.equal(Buffer.from(png).toString('ascii',1,4),'PNG');
      console.log(name,'navigation, JS and screenshot passed');
      await page.click('#go');
      assert.equal(await page.evaluate(()=>document.querySelector('h1').textContent),'Done');
      console.log(name,'click passed');
      await page.goto(url + '/second', {waitUntil:'load',timeout:8000});
      await page.goBack({waitUntil:'load',timeout:8000});
      assert.equal(page.url(),url+'/');
      await page.goForward({waitUntil:'load',timeout:8000});
      assert.equal(page.url(),url+'/second');
      console.log(name,'navigation history passed');
      if (name === 'playwright') {
        const cdp=await page.context().newCDPSession(page);
        await cdp.send("Network.enable");
        const events=[];
        for (const name of ["Created","HandshakeResponseReceived","FrameSent","FrameReceived","Closed"])
          cdp.on("Network.webSocket"+name, event=>events.push({name,...event}));
        const closed=once(cdp,"Network.webSocketClosed",{signal:AbortSignal.timeout(5000)});
        await page.evaluate(()=>{
          window.received=[];
          const socket = new WebSocket(location.origin.replace("http:","ws:")+"/echo");
          socket.binaryType="arraybuffer";
          socket.onopen=()=>{socket.send("hello");socket.send(new Uint8Array([0,255,3]));};
          socket.onmessage=e=>{
            received.push(typeof e.data==="string"?e.data:Array.from(new Uint8Array(e.data)));
            if (received.length===2) socket.close();
          };
        });
        // No intervening browser command should be needed to receive frames.
        await closed;
        assert.deepEqual(await page.evaluate(()=>received),["hello",[0,255,3]]);
        assert.equal(new Set(events.map(e=>e.requestId)).size,1);
        assert.equal(events.find(e=>e.name==="HandshakeResponseReceived").response.status,101);
        for (const direction of ["FrameSent","FrameReceived"]) {
          assert.deepEqual(events.filter(e=>e.name===direction).map(e=>[e.response.opcode,e.response.payloadData]),
            [[1,"hello"],[2,"AP8D"]]);
        }
        await cdp.detach();
        console.log("Idle CDP socket, handshake, text and binary frames passed");
        const before=await page.evaluate(()=>{
          const c = window.busyChannel = new MessageChannel();
          window.turns=0;
          window.painted=false;
          c.port1.onmessage=()=>{turns++;c.port2.postMessage(null)};
          c.port2.postMessage(null);
          requestAnimationFrame(()=>window.painted=true);
          return performance.now();
        });
        await page.waitForTimeout(80);
        await page.waitForFunction(()=>turns>0 && painted);
        await page.click("#go");
        assert.ok(await page.evaluate(()=>{
          busyChannel.port1.close();busyChannel.port2.close();
          return performance.now();
        }) >= before + 50);
        assert.equal(await page.textContent("h1"),"Done");
        console.log("Controller clock, frames and click while a message queue is busy passed");
        await page.route('**/intercept',r=>r.fulfill({status:201,contentType:'text/html',body:'<title>Routed</title><h1>From interceptor</h1>'}));
      } else {
        await page.setRequestInterception(true);
        page.on('request', r=>r.respond({status:201,contentType:'text/html',body:'<title>Routed</title><h1>From interceptor</h1>'}));
      }
      const intercepted = await page.goto(url+'/intercept',{waitUntil:'load',timeout:8000});
      assert.equal(intercepted.status(),201);
      assert.equal(await page.title(),'Routed');
      console.log(name,'document interception passed');
      await page.close();
      if (name === "playwright") {
        const a = await browser.newContext({permissions:["clipboard-read","clipboard-write"]});
        const b = await browser.newContext({permissions:["clipboard-read","clipboard-write"]});
        try {
          const one = await a.newPage(), two = await a.newPage(), other = await b.newPage();
          for (const p of [one,two,other]) await p.goto(url,{waitUntil:"load",timeout:8000});
          await one.evaluate(()=>navigator.clipboard.writeText("private to a"));
          const read = p => p.evaluate(()=>navigator.clipboard.readText().catch(e=>e.name));
          assert.equal(await read(two),"private to a");
          assert.equal(await read(other),"");
          await a.clearPermissions();
          assert.equal(await read(one),"NotAllowedError");
          assert.equal(await read(two),"NotAllowedError");
          assert.equal(await read(other),"");
          console.log("Virtual clipboards and grants stay inside their browser context");
        } finally {await a.close();await b.close();}
      }
    } finally { await browser.close(); }
  });
}
async function mcpTest(endpoint) {
  const {Client}=require('@modelcontextprotocol/sdk/client/index.js');
  const {StdioClientTransport}=require('@modelcontextprotocol/sdk/client/stdio.js');
  const {StreamableHTTPClientTransport}=require('@modelcontextprotocol/sdk/client/streamableHttp.js');
  const transport=endpoint?new StreamableHTTPClientTransport(new URL('/mcp',endpoint)):
    new StdioClientTransport({command:bin,args:['mcp','--allow-private-networks']});
  const client=new Client({name:'Crowser client test',version:'1'});
  await client.connect(transport);
  try {
    assert.equal((await client.listTools()).tools.length,24);
    async function call(name,args) {
      const r=await client.callTool({name,arguments:args});
      assert.ok(!r.isError,r.content[0].text);
      return r.content;
    }
    await call('goto',{url});
    assert.match((await call('markdown',{selector:'h1'}))[0].text,/# Tea/);
    await call('click',{selector:'#go'});
    assert.match((await call('markdown',{selector:'h1'}))[0].text,/# Done/);
    const image=(await call('screenshot',{})).find(c=>c.type==='image');
    assert.equal(Buffer.from(image.data,'base64').toString('ascii',1,4),'PNG');
    console.log('MCP',endpoint?'HTTP':'stdio','passed');
    if(endpoint)await transport.terminateSession();
  } finally {await client.close();}
}
try {
  if(mode==='mcp'||mode==='all'){await mcpTest();await server('--mcp',mcpTest);}
  for(const name of ['playwright','puppeteer'])if(mode==='all'||mode===name)await browserTest(name);
} finally {fixture.close();}
