// Three live browsers, a single native WebSocket client, loopback traffic only.
// Use the isolated Linux lab described in tests/wpt/README.md.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {readFileSync, mkdtempSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {tmpdir, cpus} from 'node:os';
import {resolve, join} from 'node:path';
import {pathToFileURL} from 'node:url';

const [crowser,blood,chrome,png,output,samples='300',skip='12']=process.argv.slice(2);
const runs=Number(samples),warmup=Number(skip);
assert.ok(output && Number.isInteger(runs) && runs>=6 && runs%6===0 && Number.isInteger(warmup) && warmup>0,
  'Use cdp_latency.mjs CROWSER BLOOD CHROME_SHELL PNG_MODULE OUTPUT [RUNS_MULTIPLE_OF_SIX] [WARMUP]');
const {decode}=await import(pathToFileURL(resolve(png)));
const hash=b=>createHash('sha256').update(b).digest('hex');
const files={crowser,blood,chrome};
const flags=['--headless=new','--no-sandbox','--disable-gpu','--disable-lcd-text','--font-render-hinting=slight','--hide-scrollbars','--disable-back-forward-cache'];
assert.ok(process.getuid?.()!==0,'Launch in the lab as an unprivileged user');
if (process.platform==='linux') {
  const route=readFileSync('/proc/net/route','utf8');
  assert.ok(!route.split('\n').some(s=>s.split(/\s+/)[1]==='00000000'),'Use an isolated loopback namespace');
}
const result={runs,warmup,cpu:cpus()[0].model,platform:process.platform,arch:process.arch,node:process.version,
  script:hash(readFileSync(new URL(import.meta.url))),png:hash(readFileSync(png)),flags,browsers:{},jobs:[]};
const article='<!doctype html><meta charset=utf-8><title>Garden guide</title>'+
  '<style>body{margin:0}#box{width:240px;height:80px}p{margin:0;line-height:18px}</style>'+
  '<main>'+Array.from({length:100},(_,i)=>'<p data-n="'+i+'">Plot '+i+' has <strong>'+(i+1)+' trees</strong></p>').join('')+
  '</main><div id="box"></div><button id="button">Count</button><section id="list"></section>';
const painting='<!doctype html><title>Canvas</title><style>body{margin:0;background:white}'+
  'div{background:#1e6091;width:192px;height:96px}section{background:#e9c46a;width:256px;height:128px}</style><div></div><section></section>';
const origin=createServer((req,res)=>{
  if(!/^\/(article|paint)\?/.test(req.url)){res.writeHead(404);res.end();return}
  const body=req.url.startsWith('/article')?article:painting;
  res.writeHead(200,{'content-type':'text/html; charset=utf-8','cache-control':'no-store','content-length':Buffer.byteLength(body)});
  res.end(body);
});
origin.listen(0,'127.0.0.1');
await once(origin,'listening');
const base='http://127.0.0.1:'+origin.address().port+'/';
const children=[],connections=[];
function open(child) {
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(new Error('No DevTools address')),20000);
    let log='';
    child.stderr.on('data',chunk=>{
      log=(log+String(chunk)).slice(-16384);
      const address=log.match(/DevTools listening on (ws:\/\/[^\s]+)\r?\n/);
      if(address){clearTimeout(timer);resolve(address[1])}
    });
    child.once('error',e=>{clearTimeout(timer);reject(e)});
    child.once('exit',code=>{clearTimeout(timer);reject(new Error('Exited '+code+' '+log.slice(-400)))});
  });
}
async function connect(name,binary) {
  const dir=mkdtempSync(join(tmpdir(),'crowser-latency-'));
  const child=spawn(resolve(binary),[...(name==='chrome'?flags:[]),'--remote-debugging-port=0','--user-data-dir='+dir,'about:blank'],
      {stdio:['ignore','ignore','pipe']});
  children.push(child);
  const ws=new WebSocket(await open(child));
  connections.push(ws);
  await once(ws,'open');
  const pending=new Map();
  let serial=0,sid;
  function wait(key) {
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{pending.delete(key);reject(new Error(name+' timed out on '+key))},15000);
      pending.set(key,m=>{
        clearTimeout(timer);pending.delete(key);
        if(m.error)reject(new Error(name+' '+JSON.stringify(m.error)));else resolve(m.result??m.params);
      });
    });
  }
  ws.onmessage=e=>{
    const m=JSON.parse(e.data);
    if(m.id!=null)pending.get(m.id)?.(m);
    else if(m.sessionId===sid)pending.get(m.method)?.(m);
  };
  function send(method,params={}) {
    const id=++serial;
    const reply=wait(id);
    ws.send(JSON.stringify({id,method,params,sessionId:sid}));
    return reply;
  }
  const version=await send('Browser.getVersion');
  result.browsers[name]={sha256:hash(readFileSync(binary)),product:version.product,userAgent:version.userAgent};
  const {targetId}=await send('Target.createTarget',{url:'about:blank'});
  sid=(await send('Target.attachToTarget',{targetId,flatten:true})).sessionId;
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Emulation.setDeviceMetricsOverride',{width:640,height:480,deviceScaleFactor:1,mobile:false});
  const evaluate=async expression=>{
    const r=await send('Runtime.evaluate',{expression,returnByValue:true});
    if(r.exceptionDetails)throw new Error(name+' '+JSON.stringify(r.exceptionDetails));
    return r.result.value;
  };
  async function load(page,n) {
    const ready=wait('Page.loadEventFired');
    const [nav]=await Promise.all([send('Page.navigate',{url:base+page+'?'+n}),ready]);
    if(nav.errorText)throw new Error(name+' '+nav.errorText);
  }
  return {send,evaluate,load};
}
const area=640*480*4;
const reference=Buffer.alloc(area,255);
for(let y=0;y<224;y++){
  for(let x=0;x<(y<96?192:256);x++)reference.writeUInt32BE(y<96?0x1e6091ff:0xe9c46aff,(y*640+x)*4);
}
const jobs=[
  ['Navigate and verify 100 paragraphs',async (b,n)=>{
    await b.load('article',n);
    return b.evaluate('[document.title,document.querySelectorAll("p").length,document.querySelector("p:last-child").textContent]');
  },['Garden guide',100,'Plot 99 has 100 trees']],
  ['Evaluate one expression',b=>b.evaluate('6*7'),42],
  ['Query 100 DOM nodes',b=>b.evaluate('Array.from(document.querySelectorAll("main > p strong"),e=>e.textContent)'),
    Array.from({length:100},(_,i)=>(i+1)+' trees')],
  ['Build and read 200 list items',b=>b.evaluate('(()=>{const out=document.getElementById("list"),f=document.createDocumentFragment();for(let i=0;i<200;i++){let li=document.createElement("li");li.textContent=String(i*i);f.appendChild(li)}out.replaceChildren(f);return [out.childElementCount,out.lastElementChild.textContent]})()'),[200,'39601']],
  ['Dispatch 50 DOM events',b=>b.evaluate('(()=>{let n=0;const x=document.getElementById("button"),f=()=>n++;x.addEventListener("count",f);for(let i=0;i<50;i++)x.dispatchEvent(new Event("count",{bubbles:true}));x.removeEventListener("count",f);return n})()'),50],
  ['Change style and measure geometry',async (b,n)=>b.evaluate('(()=>{const x=document.getElementById("box");x.style.width="'+(260+(n&1))+'px";const r=x.getBoundingClientRect();return [r.width,r.height]})()'),n=>[260+(n&1),80]],
  ['Parse and sum 1,000 integers',b=>b.evaluate('(()=>{const rows=JSON.parse("["+Array.from({length:1000},(_,i)=>i).join(",")+"]");return rows.reduce((a,x)=>a+x,0)})()'),499500],
  ['Capture 640 × 480 PNG',b=>b.send('Page.captureScreenshot',{format:'png',fromSurface:true}),null]
];
const orders=[
  ['crowser','blood','chrome'],['blood','chrome','crowser'],['chrome','crowser','blood'],
  ['chrome','blood','crowser'],['blood','crowser','chrome'],['crowser','chrome','blood']
];
result.orders=orders;
try{
  const browsers={};
  for(const [name,path] of Object.entries(files))browsers[name]=await connect(name,path);
  for(const [label,run,expected] of jobs) {
    const rows=[];
    let n=0;
    for(;n<runs+warmup;n++){
      const order=orders[n%orders.length];
      // Avoid retaining thousands of detached nodes in a single document.
      if(run!==jobs[0][1] && n%24===0)for(const key of order)
        await browsers[key].load(expected===null?'paint':'article',n);
      const times={};
      for(const key of order) {
        const start=process.hrtime.bigint();
        const value=await run(browsers[key],n);
        times[key]=Number(process.hrtime.bigint()-start);
        if(expected===null){
          const img=decode(Buffer.from(value.data,'base64'));
          assert.ok(img.w===640 && img.h===480 && img.data.equals(reference),key+' PNG pixel mismatch');
        }else assert.deepEqual(value,typeof expected==='function'?expected(n):expected,key+' '+label);
      }
      if(n>=warmup)rows.push(times);
    }
    const samples_ns=rows.map(({crowser,blood,chrome})=>[crowser,blood,chrome]);
    result.jobs.push({label,samples_ns});
    console.log(label,...[0,1,2].map(i=>(samples_ns.map(r=>r[i]).sort((a,b)=>a-b)[runs/2]/1e6).toFixed(3)));
  }
  writeFileSync(output,JSON.stringify(result)+'\n',{flag:'wx'});
}finally{
  for(const ws of connections)ws.close();
  for(const child of children)if(child.exitCode===null)child.kill('SIGTERM');
  origin.closeAllConnections();
  origin.close();
}
