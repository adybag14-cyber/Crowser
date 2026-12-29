// Diagnostic CLI capture. The Linux profiler observes only the test process.
import assert from 'node:assert/strict';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {existsSync} from 'node:fs';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {isolated} from './transport.mjs';
const [binary,area,name,op,amount,output,mode='fp']=process.argv.slice(2);
isolated();
const lab=resolve(area), n=Number(amount);
assert(Number.isInteger(n) && n>0 && ['load','update','move','filter','restore'].includes(op));
assert(['react','preact','svelte','vue'].includes(name));
assert(!existsSync(output));
process.env.BB_LAB=join(lab,'scratch');
const {serve}=await import(pathToFileURL(join(lab,'test-source/lab/server.mjs')));
const web=await serve({tmp:join(lab,'scratch/rendering')});
try {
  const url=web.origin+'/tmp/'+name+'/index.html';
  const expression=op==='load'?'document.querySelector("main").childElementCount':
    '(()=>{let last;for(let i=0;i<'+n+';i++)last=showList("'+op+'",i*71+111);return last})()';
  const exec=[resolve(binary),'eval',url,'--viewport','800x600','--script',expression,'--timeout','60000','--json'];
  const args=mode==='stats'?exec:
    [join(lab,'perf'),'record','--no-buildid-cache','-e','cpu-clock:u','-F','501','-o',resolve(output),'--call-graph',mode,'--',...exec];
  const begin=performance.now();
  const child=spawn(args[0],args.slice(1),{stdio:['ignore','pipe','inherit'],timeout:85000,
    env:{...process.env,LD_LIBRARY_PATH:lab,CATPAW_RENDER_STATS:mode==='stats'?'1':'0'}});
  let response='';
  child.stdout.on('data',buf=>response+=buf);
  const [code,signal]=await once(child,'exit');
  assert.equal(code,0,String(signal||response.slice(0,120)));
  const result=JSON.parse(response);
  const length=op==='filter'?Array.from({length:1000},(_,i)=>i).filter(i=>(i+111+(n-1)*71)%3).length:1000;
  assert.deepEqual(result.data,op==='load'?length:[length,length*24,(length-1)*24,24]);
  console.log(name,op,n,result.data,Math.round(performance.now()-begin)+' ms overall');
}finally{await web.close()}
