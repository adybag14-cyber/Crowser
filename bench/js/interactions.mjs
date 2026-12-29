// Run in an unprivileged, loopback-only Linux namespace using Node 24.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {cpus} from 'node:os';
import {readFileSync,existsSync,writeFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {isDeepStrictEqual} from 'node:util';
import {cases, page, expectedRows, reference} from './workloads.mjs';
import {launch, isolated, hash} from './transport.mjs';

const [binary,blood,shell,png,output,rounds='12',filter='.',start='0'] = process.argv.slice(2);
const runs = Number(rounds), warmup = 3;
const names=['crowser','blood','chrome'];
const files={crowser:binary,blood,chrome:shell};
const {decode}=await import(pathToFileURL(resolve(png)));
assert(!existsSync(output) && Number.isInteger(runs) && runs>0 && runs%6===0);
isolated();
const orders=[
 ['crowser','blood','chrome'],['blood','chrome','crowser'],['chrome','crowser','blood'],
 ['chrome','blood','crowser'],['blood','crowser','chrome'],['crowser','chrome','blood'],
];
const subset=cases.filter(([id])=>new RegExp(filter).test(id));
assert(subset.length);
const pages=new Map(subset.map(([kind])=>['/'+kind,Buffer.from(page(kind))]));
const server=createServer((req,res)=>{
  const bytes=pages.get(req.url.split('?')[0]);
  if(!bytes){res.writeHead(404);res.end();return;}
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Content-Length':bytes.length,'Cache-Control':'no-store'});
  res.end(bytes);
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const origin='http://127.0.0.1:'+server.address().port;
const result={runs,warmup,utc:new Date().toISOString(),node:process.version,
  cpu:cpus()[0].model,platform:process.platform,arch:process.arch,
  sources:Object.fromEntries(['transport','workloads','interactions'].map(k=>[k,hash(readFileSync(new URL(k+'.mjs',import.meta.url)))])),
  png:hash(readFileSync(png)),browsers:{},orders,jobs:[]};
const browsers={},targets={};
const median=a=>{
  const sorted=[...a].sort((x,y)=>x-y),mid=sorted.length>>1;
  return (sorted[mid]+sorted[mid-1])/2;
};
async function reset(key,id,n) {
  if(targets[key])await targets[key].dispose();
  const tab=targets[key]=await browsers[key].page(640,480);
  await tab.navigate(origin+'/'+id+'?'+n);
  assert.equal(await tab.evaluate('typeof runTask'),'function');
  assert.deepEqual(tab.errors,[]);
}
function checkPixels(encoded,seed) {
  const img=decode(Buffer.from(encoded,'base64'));
  assert.equal(img.w,640);assert.equal(img.h,480);
  for(let y=0;y<480;y++){
    for(let x=0;x<640;x++){
      const i=20*(y>>5)+(x>>5);
      if(img.data.readUInt32BE((y*640+x)*4)!==((i+seed)%2?0x2255aaff:0xeeaa44ff))
        throw Error('Unexpected tile color at '+x+','+y);
    }
  }
}
try {
  for(const name of names){
    browsers[name]=await launch(name,files[name]);
    result.browsers[name]=browsers[name].identity;
  }
  for(const [id,title] of subset) {
    const job={id,title,fixture:hash(pages.get('/'+id)),samples:[],errors:{}};
    result.jobs.push(job);
    for(let r=-warmup;r<runs;r++) {
      const seed=1001+(r+warmup)*73+Number(start);
      const expected=reference(id,seed);
      const proof=id==='paint' ? null : expectedRows(id,seed);
      const sample={seed,ns:{}};
      const order=orders[((r+6)%6+Math.floor(Math.max(r,0)/6))%6];
      for(const name of order) {
        if(job.errors[name])continue;
        try {
          if(r===-warmup || (r>0 && r%12===0))await reset(name,id,r);
          const target=targets[name];
          const expression='runTask('+seed+')';
          const begin=process.hrtime.bigint();
          const actual=await target.evaluate(expression);
          const snap=id==='paint'?(await target.call('Page.captureScreenshot',{format:'png',fromSurface:true})).data:null;
          const ns=Number(process.hrtime.bigint()-begin);
          if(!isDeepStrictEqual(actual,expected))throw Error('Output mismatch: '+JSON.stringify(actual)?.slice(0,100)+' expected '+JSON.stringify(expected));
          if(id==='paint')checkPixels(snap,seed);
          else if(['mount','template','patch','layout'].includes(id)){
            const rows=await target.evaluate('readRows()');
            if(!isDeepStrictEqual(rows,proof))throw Error('Row data mismatch');
          }
          if(target.errors.length)throw Error(target.errors[0]);
          sample.ns[name]=ns;
        }catch(e){
          job.errors[name]={round:r,message:String(e.message).slice(0,230)};
          if(targets[name])await targets[name].dispose().catch(()=>{});
          delete targets[name];
          if(!browsers[name].alive()){
            await browsers[name].close();
            browsers[name]=await launch(name,files[name]);
          }
        }
      }
      if(r>=0)job.samples.push(sample);
    }
    console.log(id,...names.map(k=>job.errors[k]?'FAIL '+k+' '+job.errors[k].message:(median(job.samples.map(s=>s.ns[k]))/1e6).toFixed(3)));
  }
  writeFileSync(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}finally{
  for(const browser of Object.values(browsers))await browser.close();
  await new Promise(done=>server.close(done));
}
