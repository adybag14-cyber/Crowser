// Render the same keyed inventory in four independent production bundles.
// All application mutation happens through each framework's rendering API.
import {launch,hash,isolated} from './transport.mjs';
import {readFileSync,writeFileSync,existsSync} from 'node:fs';
import {join} from 'node:path';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {cpus} from 'node:os';
import assert from 'node:assert/strict';
import {isDeepStrictEqual} from 'node:util';

const [binary,blood,shell,folder,output,count='6',filter='.']=process.argv.slice(2);
isolated();
const runs=Number(count);
assert(!existsSync(output) && Number.isInteger(runs) && runs>0 && runs%6===0);
const manifest=JSON.parse(readFileSync(join(folder,'manifest.json'),'utf8'));
const files=new Map();
const kinds=['load','update','move','filter','restore'];
const agents=['crowser','blood','chrome'];
const paths={crowser:binary,blood,chrome:shell};
const orders=[['crowser','blood','chrome'],['blood','chrome','crowser'],['chrome','crowser','blood'],
              ['chrome','blood','crowser'],['blood','crowser','chrome'],['crowser','chrome','blood']];
const subjects=manifest.entries.filter(e=>new RegExp(filter).test(e.id));
assert(subjects.length);
for(const row of subjects){
  assert(['react','vue','preact','svelte'].includes(row.id));
  for(const [file,key] of [['app.js','script'],['index.html','html']]) {
    const data=readFileSync(join(folder,row.id,file));assert.equal(hash(data),row[key]);
    files.set('/'+row.id+'/'+file,data);
  }
}
const server=createServer((req,res)=>{
  const url=req.url.split('?')[0];
  const data=files.get(url);
  if(!data){res.writeHead(404);res.end();return;}
  res.writeHead(200,{'Content-Length':data.length,'Content-Type':url.endsWith('.html')?'text/html; charset=utf-8':'text/javascript',
    'Cache-Control':'no-store'});res.end(data);
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const origin='http://127.0.0.1:'+server.address().port;
const result={runs,warmup:1,utc:new Date().toISOString(),manifest,browsers:{},orders,
  cpu:cpus()[0].model,platform:process.platform,node:process.version,
  transport:hash(readFileSync(new URL('./transport.mjs',import.meta.url))),
  driver:hash(readFileSync(new URL(import.meta.url))),scenarios:[]};
const browsers={};
function expected(kind,seed){
  const rows=[];
  for(let i=0;i<1000;i++){
    const key=kind==='move'?(i+seed)%1000:i;
    if(kind==='filter'&&(key+seed)%3===0) continue;
    const patch=kind==='update'&&key%10===0;
    rows.push([String(key),((key%7===0)!==patch)?'hot':'row',String(key),
      patch?'Batch '+seed+' part '+key:'Part '+key,String(patch?(seed+key)%101:key*31%97)]);
  }
  return rows;
}
async function exercise(item,name,round,seed){
  const page=await browsers[name].page(800,600);
  const data={};
  try {
    for(const op of kinds){
      const ref=expected(op,seed);
      const begin=process.hrtime.bigint();
      let geometry;
      if(op==='load'){
        await page.navigate(origin+'/'+item.id+'/index.html?trial='+round,30000);
        geometry=await page.evaluate('(()=>{const el=document.querySelector("main"),r=el.lastElementChild.getBoundingClientRect();return [el.childElementCount,el.offsetHeight,r.y,r.height]})()');
      } else {
        geometry=await page.evaluate('showList("'+op+'",'+seed+')');
      }
      const interval=Number(process.hrtime.bigint()-begin);
      const box=[ref.length,ref.length*24,(ref.length-1)*24,24];
      if(!isDeepStrictEqual(geometry,box))throw Error(op+' geometry '+JSON.stringify(geometry)+' expected '+JSON.stringify(box));
      const text=await page.evaluate('readList()');
      if(!isDeepStrictEqual(text,ref)){
        const n=ref.findIndex((row,i)=>!isDeepStrictEqual(row,text[i]));
        throw Error(op+' at row '+n+' observed '+JSON.stringify(text[n])+' expected '+JSON.stringify(ref[n]));
      }
      if(page.errors.length)throw Error(op+' '+page.errors[0]);
      data[op]=interval;
      if(op==='update'||op==='move')await page.evaluate('showList("initial",0)');
    }
  }catch(e){
    throw Error([e.message,...page.errors].join(' ').slice(0,360));
  }finally{await page.dispose();}
  return data;
}
try {
  for(const name of agents){
    browsers[name]=await launch(name,paths[name]);
    result.browsers[name]=browsers[name].identity;
  }
  for(const item of subjects){
    const scenario={id:item.id,samples:[],errors:{}};
    result.scenarios.push(scenario);
    for(let r=-1;r<runs;r++) {
      const sample={seed:111+(r+1)*71,ns:{}};
      for(const name of orders[(r+6+Math.max(0,Math.floor(r/6)))%6]){
        if(scenario.errors[name])continue;
        try {sample.ns[name]=await exercise(item,name,r,sample.seed);}
        catch(e) {
          console.log('FAIL',item.id,name,r,String(e.message).slice(0,260));
          scenario.errors[name]={round:r,message:String(e.message).slice(0,360)};
          if(!browsers[name].alive()){
            await browsers[name].close();
            browsers[name]=await launch(name,paths[name]);
          }
        }
      }
      if(r>=0)scenario.samples.push(sample);
    }
    for(const op of kinds){
      const medians=agents.map(name=>{
        if(scenario.errors[name])return 'failed';
        const v=scenario.samples.map(s=>s.ns[name][op]).sort((a,b)=>a-b);
        return ((v[runs/2-1]+v[runs/2])/2e6).toFixed(2);
      });
      console.log(item.id,op,...medians);
    }
  }
  writeFileSync(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}finally{
  for(const browser of Object.values(browsers))await browser.close();
  await new Promise(done=>server.close(done));
}
