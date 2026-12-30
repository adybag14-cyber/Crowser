// Hold many snapshots of the same unchanged document. Check that each
// list is distinct and retains its original members after a mutation.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createServer} from 'node:http';
import {setTimeout as delay} from 'node:timers/promises';
import {hash, isolated, launch} from './transport.mjs';
import {sampler} from './process_tree.mjs';

const [engine, binary, output, amount='1536', widths='128,2048'] = process.argv.slice(2);
isolated();
assert(['crowser','blood','chrome'].includes(engine));
assert(output && !existsSync(output));
const size = Number(amount);
const slots = widths.split(',').map(Number);
assert(Number.isInteger(size) && size >= 100 && size <= 8192);
assert(slots.length > 0 && slots.length <= 10 && new Set(slots).size === slots.length);
assert(slots.every(n => Number.isInteger(n) && n >= 1 && n <= 4096 && n * size <= 4000000));

function source(n) {
  return `<!doctype html><title>Snapshots</title><main>${'<span class="mark"></span>'.repeat(n)}</main><script>
    const root=document.querySelector('main');
    const nodes=Array.from(root.children);
    const stored=[];
    function grow(count) {
      while(stored.length<count) {
        const list=root.querySelectorAll('.mark');
        list.order=stored.length;
        stored.push(list);
      }
      return stored.length;
    }
    function readAll(){
      let sum=0;
      for(let i=0;i<stored.length;i++){
        const list=stored[i], j=i%nodes.length;
        if(list.order!==i || list[j]!==nodes[j] || list.length!==nodes.length) throw Error('changed snapshot');
        sum+=list.length+i;
      }
      return sum;
    }
    function detach(){
      root.replaceChildren();
      if(root.querySelectorAll('.mark').length!==0)throw Error('stale current result');
      return readAll();
    }
  </script>`;
}
function sum(n,count){
  return n*count + count*(count-1)/2;
}
const pages = new Map(slots.map(n => ['/'+n,source(n)]));
pages.set('/idle', '<!doctype html><title>Idle</title>');
const server = createServer((req,res) => {
  res.writeHead(pages.has(req.url) ? 200 : 404, {'content-type':'text/html; charset=utf-8','cache-control':'no-store'});
  res.end(pages.get(req.url) || '');
});
server.listen(0, '127.0.0.1');
await once(server, 'listening');
const origin = 'http://127.0.0.1:'+server.address().port;
const record = {size, slots, utc:new Date().toISOString(), node:process.version, units:'KiB',
  driver:hash(readFileSync(new URL(import.meta.url))),
  sampler:hash(readFileSync(new URL('process_tree.mjs',import.meta.url))),
  transport:hash(readFileSync(new URL('transport.mjs',import.meta.url))),
  trials:[]};
try {
  for (const n of slots) {
    const browser = await launch(engine, binary);
    try {
      if (record.browser) assert.deepEqual(browser.identity,record.browser);
      else record.browser = browser.identity;
      const tab = await browser.page(800,600);
      const read = sampler(browser.pid);
      const trial = {n, html:hash(source(n)), empty:read(), samples:[]};
      await tab.navigate(origin+'/'+n);
      assert.equal(await tab.evaluate('grow(10);readAll()'), sum(n,10));
      trial.warm = read();
      for (const count of [Math.floor(size/2), size]) {
        assert.equal(await tab.evaluate('grow('+count+')',false,60000),count);
        const total = await tab.evaluate('readAll()',false,60000);
        assert.equal(total,sum(n,count));
        assert.deepEqual(tab.errors,[]);
        trial.samples.push({count, total, ...read()});
      }
      trial.detachedTotal = await tab.evaluate('detach()',false,60000);
      assert.equal(trial.detachedTotal,sum(n,size));
      assert.deepEqual(tab.errors,[]);
      await tab.navigate(origin+'/idle');
      assert.equal(await tab.evaluate('document.title'),'Idle');
      trial.navigated = read();
      await tab.dispose();
      await delay(150);
      trial.disposed = read();
      const last = trial.samples.at(-1);
      record.trials.push(trial);
      console.log(n,'nodes',size,'lists. Anonymous KiB',last.anon,'increase',last.anon-trial.warm.anon);
    } finally {
      await browser.close();
    }
  }
  writeFileSync(output,JSON.stringify(record)+'\n',{flag:'wx'});
} finally {
  await new Promise(resolve=>server.close(resolve));
}
