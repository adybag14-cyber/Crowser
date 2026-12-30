// Run in the same private Linux namespace as the other memory fixtures.
// One tab stays alive while cyclic data in a second document is released.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {setTimeout as delay} from 'node:timers/promises';
import {hash, isolated, launch} from './transport.mjs';
import {sampler} from './process_tree.mjs';

const [binary, output, mode='auto', count='3', amount='50000'] = process.argv.slice(2);
isolated();
const runs=Number(count), size=Number(amount);
assert(Number.isInteger(runs) && runs>0 && runs<=30);
assert(Number.isInteger(size) && size>=2000 && size<=250000);
assert(['auto','explicit','callbacks'].includes(mode));
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
  res.end('<!doctype html><title>Document lifetime</title><main></main>');
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const origin='http://127.0.0.1:'+server.address().port;
const record={runs,size,mode,utc:new Date().toISOString(),driver:hash(readFileSync(new URL(import.meta.url))),
  samples:[],units:'KiB for process samples and bytes for heap counters'};
const browser=await launch('crowser',binary);
record.browser=browser.identity;
const read=sampler(browser.pid);
try{
  const keep=await browser.page();
  await keep.navigate(origin+'/kept');
  assert.equal(await keep.evaluate('globalThis.stillHere={n:17};stillHere.self=stillHere;stillHere.n'),17);
  const checkKeeper=async()=>assert.deepEqual(await keep.evaluate('[stillHere.n,stillHere.self===stillHere,document.title]'),
    [17,true,'Document lifetime']);
  const heap=async tab=>tab.call('Runtime.getHeapUsage',{});
  record.empty=read();
  for(let i=0;i<runs;i++){
    const page=await browser.page();
    await page.navigate(origin+'/active'+i);
    const row={before:read(),initialHeap:await heap(page)};
    assert.deepEqual(await page.evaluate(`(()=>{
      const nodes=Array.from({length:${size}},(_,n)=>({n}));
      for(let i=0;i<nodes.length;i++)nodes[i].next=nodes[(i+1)%nodes.length];
      globalThis.head=nodes[0];
      const m=document.querySelector('main');
      for(let i=0;i<1100;i++)m.appendChild(document.createElement('span'));
      ${mode==='callbacks'?`
        // Each listener retains the graph until its native handle is dropped.
        globalThis.bus = new MessageChannel();
        bus.port1.onmessage = () => nodes[24];
        window.addEventListener('resize', () => nodes[25]);
        m.addEventListener('click', () => nodes[26]);
        globalThis.observer = new MutationObserver(() => nodes[27]);
        observer.observe(m,{childList:true});
      `:''}
      return [head.next.n,nodes[nodes.length-1].next===head,m.childElementCount];
    })()`,false,90000),[1,true,1100]);
    row.heldHeap=await heap(page);
    row.held=read();
    if(mode==='explicit'){
      assert(row.heldHeap.usedSize>row.initialHeap.usedSize);
      assert(row.heldHeap.totalSize>=row.heldHeap.usedSize);
      await page.call('HeapProfiler.collectGarbage',{});
      assert.equal(await page.evaluate('head.next.next.n'),2);
      await checkKeeper();
      assert.equal(await page.evaluate('delete globalThis.head'),true);
      await page.call('HeapProfiler.collectGarbage',{});
      row.releasedHeap=await heap(page);
      assert(row.releasedHeap.usedSize<row.heldHeap.usedSize);
      row.released=read();
    }
    await page.navigate(origin+'/empty');
    assert.equal(await page.evaluate('typeof head'), 'undefined');
    row.navigatedHeap=await heap(page);
    row.navigated=read();
    if(mode==='callbacks'){
      await page.call('HeapProfiler.collectGarbage',{});
      row.idleHeap=await heap(page);
      row.idle=read();
      // A manual GC should not discover the entire previous graph still
      // waiting to be reclaimed. Allow space for the new page's own objects.
      const graph=row.heldHeap.usedSize-row.initialHeap.usedSize;
      assert(graph>0);
      assert(row.navigatedHeap.usedSize-row.idleHeap.usedSize < graph/2,
        'callbacks kept the discarded document alive through navigation');
    }
    assert.deepEqual(page.errors,[]);
    await page.dispose();
    await delay(150);
    row.closed=read();
    await checkKeeper();
    record.samples.push(row);
    console.log(i,row.held.pss,row.navigated.pss,row.closed.pss,row.heldHeap.usedSize,row.navigatedHeap.usedSize);
  }
  assert.deepEqual(keep.errors,[]);
  await keep.dispose();
  await delay(150);
  record.final=read();
  writeFileSync(output,JSON.stringify(record)+'\n',{flag:'wx'});
}finally{
  await browser.close();
  await new Promise(resolve=>server.close(resolve));
}
