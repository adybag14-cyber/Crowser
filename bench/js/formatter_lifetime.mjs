// Exercise the edge from DateTimeFormat to its bound format function.
// A WeakRef provides a direct liveness observation independent of the
// allocator's decision to return pages to the operating system.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync,writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {hash,isolated,launch} from './transport.mjs';
import {sampler} from './process_tree.mjs';

const [binary,destination,amount='512',passes='3'] = process.argv.slice(2);
const count=Number(amount),batches=Number(passes);
isolated();
assert(Number.isInteger(count)&&count>=8&&count<=4096);
assert(Number.isInteger(batches)&&batches>=1&&batches<=8);
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
  res.end('<!doctype html><title>Formatter lifetime</title><main></main>');
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const script=`(()=>{
  const held=[],watch=[];
  for(let i=0;i<${count};i++){
    const owner=new Intl.DateTimeFormat("en-US",{year:"numeric",timeZone:"UTC"});
    held.push(owner.format);
    if(owner.format!==held[i] || held[i](0)!=="1970")throw Error("Invalid bound method");
    watch.push(new WeakRef(owner));
  }
  globalThis.methods=held;
  globalThis.watchers=watch;
  return watch.length;
})()`;
const record={count,batches,utc:new Date().toISOString(),source:hash(script),
  driver:hash(readFileSync(new URL(import.meta.url))),
  units:{heap:'bytes',process:'KiB'},samples:[]};
try {
  const browser=await launch('crowser',binary);
  try {
    record.browser=browser.identity;
    const read=sampler(browser.pid),tab=await browser.page(600,400);
    await tab.navigate('http://127.0.0.1:'+server.address().port+'/');
    const heap=async()=>tab.call('Runtime.getHeapUsage',{});
    const collect=async()=>{
      await tab.call('HeapProfiler.collectGarbage',{});
      await tab.call('HeapProfiler.collectGarbage',{});
      return {process:read(),heap:await heap()};
    };
    const live=()=>tab.evaluate('watchers.reduce((n,w)=>n+(w.deref()!==undefined),0)');
    assert.equal(await tab.evaluate('new Intl.DateTimeFormat("en-US",{year:"numeric",timeZone:"UTC"}).format(0)'),"1970");
    record.start=await collect();
    for(let i=0;i<batches;i++){
      assert.equal(await tab.evaluate(script,false,90000),count);
      const held=await collect();
      held.live=await live();
      assert.equal(held.live,count);
      assert.equal(await tab.evaluate('globalThis.keep=methods[0];delete globalThis.methods'),true);
      const one=await collect();
      one.live=await live();
      assert.equal(await tab.evaluate('watchers[0].deref().format===keep&&keep(0)==="1970"'),true);
      assert.equal(await tab.evaluate('delete globalThis.keep'),true);
      const released=await collect();
      released.live=await live();
      assert.equal(await tab.evaluate('delete globalThis.watchers'),true);
      const idle=await collect();
      record.samples.push({held,one,released,idle});
      console.log(i,held.live,one.live,released.live,'final heap',idle.heap.usedSize,'anon',idle.process.anon);
    }
    assert.deepEqual(tab.errors,[]);
    await tab.dispose();
    writeFileSync(destination,JSON.stringify(record)+'\n',{flag:'wx'});
  }finally{await browser.close()}
}finally{await new Promise(resolve=>server.close(resolve))}
