// Diagnostic navigation and DOM calls on a persistent local debugging target.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {existsSync} from 'node:fs';
import {spawn} from 'node:child_process';
import {resolve,dirname} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {isolated,launch} from './transport.mjs';

isolated();
const [binary,tool,output,task,count,unwind='dwarf,8192'] = process.argv.slice(2);
const n=Number(count);
assert(Number.isSafeInteger(n) && n>0 && !existsSync(output));
const body='<style>body{margin:0}p{margin:0;line-height:18px}section{width:300px;height:74px}</style>'+
  '<main>'+Array.from({length:128},(_,i)=>'<p data-id="'+i+'">Record '+i+' has <strong>'+(i+1)+' entries</strong></p>').join('')+
  '</main><section></section><button>Action</button><ul></ul>';
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
  const path=new URL(req.url,'http://127.0.0.1').pathname;
  const serial=Number(path.slice(1));
  res.end('<!doctype html><title>List '+serial+'</title>'+body);
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const base='http://127.0.0.1:'+server.address().port+'/';
const browser=await launch('crowser',binary);
let profile,stop;
try {
  const tab=await browser.page(640,480);
  const load=i=>tab.navigate(base+i);
  const tasks={
    async navigate(i){
      await load(i);
      assert.deepEqual(await tab.evaluate('[document.title,document.querySelectorAll("p").length,document.querySelector("p:last-child strong").textContent]'),['List '+i,128,'128 entries']);
    },
    async query(){
      assert.deepEqual(await tab.evaluate('Array.from(document.querySelectorAll("main > p strong"), el=>el.textContent)'),Array.from({length:128},(_,i)=>(i+1)+' entries'));
    },
    async edit(i){
      const width=200+i%7;
      assert.deepEqual(await tab.evaluate('(()=>{const block=document.querySelector("section");block.style.width="'+width+'px";const r=block.getBoundingClientRect();return [r.width,r.height]})()'),[width,74]);
    },
    async evaluate(){
      assert.equal(await tab.evaluate('(12 * 7) - 4'),80);
    },
    async sum(){
      assert.equal(await tab.evaluate('(()=>{const xs=JSON.parse("["+Array.from({length:1500},(_,i)=>i*2).join(",")+"]");return xs.reduce((a,b)=>a+b,0)})()'),1500*1499);
    },
    async events(){
      assert.equal(await tab.evaluate('(()=>{const b=document.querySelector("button");let ticks=0; const on=()=>++ticks;b.addEventListener("count",on);for(let i=0;i<100;i++)b.dispatchEvent(new Event("count",{bubbles:true}));b.removeEventListener("count",on);return ticks})()'),100);
    },
    async create(){
      assert.deepEqual(await tab.evaluate('(()=>{const list=document.querySelector("ul"),frag=document.createDocumentFragment();for(let i=0;i<240;i++){const item=document.createElement("li");item.textContent=String(i*3);frag.appendChild(item)}list.replaceChildren(frag);return [list.childElementCount,list.lastElementChild.textContent]})()'),[240,'717']);
    },
  };
  assert(Object.hasOwn(tasks,task));
  await load(0);
  for(let i=1;i<=3;i++)await tasks[task](i);
  profile=spawn(resolve(tool),['record','--no-buildid-cache','-e','cpu-clock:u','-F','501',
    '--call-graph',unwind,'-o',resolve(output),'-p',String(browser.pid)],{
    stdio:['ignore','ignore','inherit'],env:{...process.env,LD_LIBRARY_PATH:dirname(resolve(tool))}});
  stop=once(profile,'exit');
  await wait(160);
  assert.equal(profile.exitCode,null);
  for(let i=0;i<n;i++) {
    if(task==='create'&&i%60===0)await load(i);
    await tasks[task](i+4);
  }
  assert.deepEqual(tab.errors,[]);
  console.log(n,task,'checks verified');
} finally {
  if(profile?.exitCode===null)profile.kill('SIGINT');
  if(stop)await stop;
  await browser.close();
  await new Promise(r=>server.close(r));
}
