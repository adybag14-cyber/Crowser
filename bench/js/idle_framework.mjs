// Observe the same 1,000 keyed records before and after a quiet period.
import {isolated, launch, hash} from './transport.mjs';
import {sampler} from './process_tree.mjs';
import {once} from 'node:events';
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {setTimeout as delay} from 'node:timers/promises';
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';

isolated();
const [binary, bundles, name, output] = process.argv.slice(2);
const manifest = JSON.parse(readFileSync(join(bundles,'manifest.json')));
const entry = manifest.entries.find(v=>v.id===name);
assert(['react','preact','svelte','vue'].includes(name) && entry);
const assets = new Map();
for(const [file,key] of [['index.html','html'],['app.js','script']]){
  const bytes = readFileSync(join(bundles,name,file));
  assert.equal(hash(bytes),entry[key]);
  assets.set('/'+name+'/'+file,bytes);
}
const server=createServer((req,res)=>{
  const data=assets.get(req.url);
  if(!data){res.writeHead(404);res.end();return}
  res.writeHead(200,{'Content-Type':req.url.endsWith('.js')?'text/javascript':'text/html; charset=utf-8',
    'Content-Length':data.length,'Cache-Control':'no-store'});
  res.end(data);
});
await once(server.listen(0,'127.0.0.1'),'listening');
const record={entry,utc:new Date().toISOString(),driver:hash(readFileSync(new URL(import.meta.url)))};
const seed=3001;
function expected(update){
  return Array.from({length:1000},(_,id)=>{
    const changed=update && id%10===0;
    return [String(id),(id%7===0)!==changed?'hot':'row',String(id),
      changed?'Batch '+seed+' part '+id:'Part '+id,String(changed?(seed+id)%101:id*31%97)];
  });
}
try{
  const b=await launch('crowser',binary);
  try{
    record.browser=b.identity;
    const read=sampler(b.pid);
    const tab=await b.page(800,600);
    const point=async(label)=>{
      const heap=await tab.call('Runtime.getHeapUsage',{},45000);
      record[label]={heap,process:read()};
      console.log(label,heap.usedSize,record[label].process.anon);
    };
    const evaluate=expression=>tab.evaluate(expression,false,90000);
    const verify=async flag=>{
      const rows=await evaluate('readList()');
      const wanted=expected(flag);
      assert.equal(rows.length,wanted.length);
      for(let i=0;i<rows.length;i++)assert.deepEqual(rows[i],wanted[i]);
      assert.deepEqual(tab.errors,[]);
    };
    await tab.navigate('http://127.0.0.1:'+server.address().port+'/'+name+'/index.html',90000);
    await verify(false);
    await point('loaded');
    assert.deepEqual(await evaluate('showList("update",'+seed+')'),[1000,24000,23976,24]);
    await verify(true);
    await point('updated');
    await delay(3200);
    await point('idle');
    await verify(true);
    assert.deepEqual(await evaluate('showList("restore",'+seed+')'),[1000,24000,23976,24]);
    await verify(false);
    await point('restored');
    await tab.dispose();
    await delay(200);
    record.closed=read();
    writeFileSync(output,JSON.stringify(record,null,2)+'\n',{flag:'wx'});
  }finally{await b.close()}
}finally{await new Promise(resolve=>server.close(resolve))}
