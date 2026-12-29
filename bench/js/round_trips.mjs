// Measure the same operations with and without controller round trips.
// Exploratory timing only. These numbers are separate from the public
// matched browser comparison, and use externally timed wall durations.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {hrtime} from 'node:process';
import {isolated,launch} from './transport.mjs';
import {page,reference,expectedRows} from './workloads.mjs';
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
isolated();
const [binary,output,start='1001',count='12',series='4']=process.argv.slice(2);
const n=Number(count),runs=Number(series);
assert(Number.isSafeInteger(n)&&n>0&&n<=64&&Number.isSafeInteger(runs)&&runs>0&&runs<=20);
const host=createServer((req,res)=>{
 const kind=new URL(req.url,'http://localhost/').pathname.slice(1);
 res.writeHead(200,{'content-type':'text/html;charset=utf-8','cache-control':'no-store'});
 res.end(page(kind));
});
host.listen(0,'127.0.0.1');await once(host,'listening');
const hash=value=>createHash('sha256').update(value).digest('hex');
const browser=await launch('crowser',binary);
const result={browser:browser.identity,start:Number(start),count:n,series:runs,driver:hash(readFileSync(new URL(import.meta.url))),jobs:{}};
assert.equal(result.browser.sha256,hash(readFileSync(binary)));
try{
  for(const kind of ['template','mount','patch','layout','events','query','models','json']){
    const check=['template','mount','patch','layout'].includes(kind);
    const modes=check?['checked','separate','batch']:['separate','batch'];
    const points=Object.fromEntries(modes.map(m=>[m,[]]));
    for(let k=0;k<runs;k++){
      const seeds=Array.from({length:n},(_,i)=>Number(start)+73*(k*n+i));
      const expected=seeds.map(s=>reference(kind,s));
      for(let m=0;m<modes.length;m++){
        const mode=modes[(m+k)%modes.length];
        const tab=await browser.page(640,480);
        try{
          await tab.navigate('http://127.0.0.1:'+host.address().port+'/'+kind);
          for(let i=0;i<2;i++)assert.deepEqual(await tab.evaluate('runTask('+(100+i)+')'),reference(kind,100+i));
          let time=0;
          if(mode==='batch'){
            const call='(()=>{const out=[];for(const i of '+JSON.stringify(seeds)+')out.push(runTask(i));return out})()';
            const begin=hrtime.bigint();
            const values=await tab.evaluate(call);
            time=Number(hrtime.bigint()-begin);
            assert.deepEqual(values,expected);
          }else{
            for(let i=0;i<n;i++){
              const call='runTask('+seeds[i]+')';
              const begin=hrtime.bigint();
              const value=await tab.evaluate(call);
              time+=Number(hrtime.bigint()-begin);
              assert.deepEqual(value,expected[i]);
              if(mode==='checked')assert.deepEqual(await tab.evaluate('readRows()'), expectedRows(kind,seeds[i]));
            }
          }
          if(check)assert.deepEqual(await tab.evaluate('readRows()'),expectedRows(kind,seeds.at(-1)));
          assert.deepEqual(tab.errors,[]);
          points[mode].push(time/n/1e6);
        }finally{await tab.dispose();}
      }
    }
    const median=a=>{const b=a.slice().sort((x,y)=>x-y);return 0.5*(b[Math.floor((b.length-1)/2)]+b[Math.floor(b.length/2)])};
    result.jobs[kind]={fixture:hash(page(kind)),points};
    console.log(kind,...modes.map(m=>m+' '+median(points[m]).toFixed(3)));
  }
  if(output){
    writeFileSync(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
  }
}finally{
  await browser.close();
  await new Promise(done=>host.close(done));
}
