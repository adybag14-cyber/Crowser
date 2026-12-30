// Isolate the controller as in the Linux process-tree driver.
import {launch, isolated, hash} from './transport.mjs';
import {sampler} from './process_tree.mjs';
import {setTimeout as delay} from 'node:timers/promises';
import {readFileSync, writeFileSync} from 'node:fs';
import assert from 'node:assert/strict';

isolated();
const [binary, output, parameter='45000', mode='check'] = process.argv.slice(2);
const count=Number(parameter);
assert(Number.isInteger(count) && count>=10000 && count<=120000);
assert(['check','baseline','pending','active'].includes(mode));
const result={count,mode,utc:new Date().toISOString(),
  driver:hash(readFileSync(new URL(import.meta.url)))};
const browser=await launch('crowser',binary);
result.browser=browser.identity;
const read=sampler(browser.pid);
try {
  const keeper=await browser.page(600,400);
  const tab=await browser.page(600,400);
  const snapshot=async()=>({heap:await tab.call('Runtime.getHeapUsage',{},30000),process:read()});
  // Listeners on both pages keep different cyclic objects alive.
  for (const [page,n] of [[keeper,7],[tab,9]]) {
    assert.equal(await page.evaluate('(()=>{ const state={n:'+n+'};state.self=state;'+
      'document.body.addEventListener("check",()=>{if(state.self===state)document.title="n"+state.n});'+
      'globalThis.key={n:3};globalThis.val=new WeakMap([[key,{n:5}]]);return true})()'),true);
  }
  const check=async()=>{
    for (const [page,n] of [[keeper,7],[tab,9]]) {
      assert.deepEqual(await page.evaluate('(()=>{document.title="";document.body.dispatchEvent(new Event("check"));'+
        'return [document.title,val.get(key).n]})()'),['n'+n,5]);
      assert.deepEqual(page.errors,[]);
    }
  };
  await check();
  result.initial=await snapshot();
  const held=await tab.evaluate('(()=>{const a=[];for(let i=0;i<'+count+
    ';i++)a.push({id:i});for(let i=0;i<a.length;i++)a[i].next=a[(i+1)%a.length];'+
    'globalThis.model=a[0];return [model.id,model.next.id,a[a.length-1].next===model]})()',false,90000);
  assert.deepEqual(held,[0,1,true]);
  result.held=await snapshot();
  assert.equal(await tab.evaluate('model=null;model===null'),true);
  result.released=await snapshot();
  if(mode==='pending'){
    const outcome=tab.evaluate('new Promise(r=>{globalThis.complete=r})',true,30000)
      .then(value=>({value}),error=>({error:String(error)}));
    assert.equal(await tab.evaluate('typeof complete'),'function');
    await delay(2200);
    result.pending=await snapshot();
    assert(result.pending.heap.usedSize>=result.released.heap.usedSize*0.9);
    assert.equal(await tab.evaluate('complete(702);delete globalThis.complete'),true);
    assert.deepEqual(await outcome,{value:702});
  }
  if(mode==='active'){
    result.pulses=[];
    for(let i=0;i<6;i++){
      await delay(350);
      result.pulses.push(await snapshot());
    }
    assert(result.pulses.every(point=>point.heap.usedSize>=result.released.heap.usedSize*0.9));
  }
  const start=performance.now();
  await delay(3100);
  result.idle=await snapshot();
  result.pause=performance.now()-start;
  await check();
  await tab.call('HeapProfiler.collectGarbage',{},30000);
  result.explicit=await snapshot();
  await check();
  await tab.dispose();
  assert.equal(await keeper.evaluate('val.get(key).n'),5);
  await keeper.dispose();
  for(const k of ['initial','held','released','idle','explicit']){
    const m=result[k];
    console.log(k,m.heap.usedSize,m.process.pss,m.process.anon);
  }
  const released=result.released.heap.usedSize, remaining=result.idle.heap.usedSize;
  assert(released > result.initial.heap.usedSize+1024*1024);
  const available=released-result.explicit.heap.usedSize;
  assert(available>1024*1024);
  if(mode!=='baseline')assert(released-remaining > available*0.8, 'idle retained most of the released graph');
  writeFileSync(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}finally{
  await browser.close();
}
