// Check both screenshot pipelines with plain pages that have no @font-face.
// Run on a machine with a Han font, or point CROWSER_FONT_DIR to a trusted
// fixture directory. Node 22+ supplies the DevTools WebSocket client.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createServer} from 'node:http';
import {mkdir,writeFile} from 'node:fs/promises';
import {resolve,join} from 'node:path';
import {createInterface} from 'node:readline';

const [executable,output]=process.argv.slice(2);
assert(executable,'Pass the Crowser executable');
const binary=resolve(executable);
const chars=['中','文'];
const images=new Map();
if(output)await mkdir(output);
const server=createServer((req,res)=>{
  const index=Number(req.url.slice(1));
  if(!Number.isInteger(index)||index<0||index>=chars.length){
    res.writeHead(404);res.end();return;
  }
  const markup='<!doctype html><html lang="zh"><meta charset=utf-8>'+
    '<style>html,body,p{margin:0;background:white;color:black;font:48px/72px serif}</style>'+
    '<p>'+chars[index]+'</p>';
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
  res.end(markup);
});
await once(server.listen(0,'127.0.0.1'),'listening');
const site='http://127.0.0.1:'+server.address().port+'/';

async function record(name,i,encoded){
  const data=Buffer.from(encoded,'base64');
  assert.equal(data.toString('ascii',1,4),'PNG');
  if(output)await writeFile(join(output,name+'-'+i+'.png'),data,{flag:'wx'});
  if(!images.has(name))images.set(name,[]);
  images.get(name).push(data);
}

async function stop(child){
  if(child.exitCode!==null || child.signalCode!==null)return;
  const done=once(child,'exit');
  child.kill();
  await done;
}

async function devtools(){
  const child=spawn(binary,['serve','--cdp','--port','0'],{stdio:['ignore','ignore','pipe']});
  let socket;
  try{
    const log=createInterface({input:child.stderr});
    const [line]=await once(log,'line',{signal:AbortSignal.timeout(15000)});
    const address=line.match(/http:\/\/[^\s]+/)[0];
    const base=new URL(address);
    assert.equal(base.hostname,'127.0.0.1');
    const [tab]=await (await fetch(new URL('/json/list',base))).json();
    assert.equal(new URL(tab.webSocketDebuggerUrl).hostname,'127.0.0.1');
    socket=new WebSocket(tab.webSocketDebuggerUrl);
    await once(socket,'open',{signal:AbortSignal.timeout(15000)});
    let id=0;
    const pending=new Map();
    socket.onmessage=({data})=>{
      const message=JSON.parse(data);
      pending.get(message.id)?.(message);
    };
    const send=(method,params={})=>new Promise((resolve,reject)=>{
      const request=++id;
      const timer=setTimeout(()=>reject(Error('Timeout for '+method)),20000);
      pending.set(request,message=>{
        clearTimeout(timer);
        pending.delete(request);
        if(message.error)reject(Error(message.error.message));
        else resolve(message.result);
      });
      socket.send(JSON.stringify({id:request,method,params}));
    });
    await send('Page.enable');
    await send('Runtime.enable');
    await send('Emulation.setDeviceMetricsOverride',{width:380,height:90,deviceScaleFactor:1,mobile:false});
    for(const [i,ch]of chars.entries()){
      const result=await send('Page.navigate',{url:site+i});
      assert(!result.errorText,result.errorText);
      const text=await send('Runtime.evaluate',{expression:'document.body.textContent',returnByValue:true});
      assert.equal(text.result.value.trim(),ch);
      for(const [name,params] of [
        ['viewport',{}],
        ['full',{captureBeyondViewport:true}],
        ['clip',{clip:{x:0,y:0,width:120,height:88,scale:1}}]
      ]){
        const shot=await send('Page.captureScreenshot',params);
        await record(name,i,shot.data);
      }
    }
  }finally{
    socket?.close();
    await stop(child);
  }
}

async function mcp(){
  const child=spawn(binary,['mcp','--tools','goto,markdown,screenshot','--allow-private-networks',
    '--window-size','380x90'],{stdio:['pipe','pipe','inherit']});
  const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
  try{
    let seq=0;
    const call=async(method,params)=>{
      const id=++seq;
      child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');
      let timer;
      try{
        const response=await Promise.race([lines.next(),new Promise((_,reject)=>{
          timer=setTimeout(()=>reject(Error('MCP deadline '+method)),20000);
        })]);
        assert(!response.done);
        const obj=JSON.parse(response.value);
        assert.equal(obj.id,id);
        assert(!obj.error && !obj.result.isError,JSON.stringify(obj).slice(0,250));
        return obj.result;
      }finally{clearTimeout(timer);}
    };
    await call('initialize',{protocolVersion:'2025-11-25',capabilities:{},clientInfo:{name:'glyph-check',version:'1'}});
    child.stdin.write(JSON.stringify({jsonrpc:'2.0',method:'notifications/initialized'})+'\n');
    const tool=(name,args={})=>call('tools/call',{name,arguments:args});
    for(const [i,c]of chars.entries()){
      await tool('goto',{url:site+i});
      const md=await tool('markdown');
      assert(md.content.some(x=>x.text?.includes(c)));
      const data=(await tool('screenshot')).content.find(x=>x.type==='image');
      assert.equal(data.mimeType,'image/png');
      await record('mcp',i,data.data);
    }
  }finally{
    child.stdin.end();
    await stop(child);
  }
}

try{
  await devtools();
  await mcp();
  assert.equal(images.size,4);
  const failures=[];
  for(const [kind,shots]of images){
    assert.equal(shots.length,2);
    const distinct=!shots[0].equals(shots[1]);
    console.log(kind,distinct?'distinct':'identical',shots.map(s=>s.length));
    if(!distinct)failures.push(kind);
  }
  assert.deepEqual(failures,[],'Identical captures for different Han characters on '+failures.join(', '));
}finally{server.close();}
