// Capture process memory while immutable closures keep different numbers
// of variables alive. Run inside the same private network as measure_tree.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createServer} from 'node:http';
import {setTimeout as delay} from 'node:timers/promises';
import {hash, isolated, launch} from './transport.mjs';
import {sampler} from './process_tree.mjs';

const [engine, binary, output, amount='32000', widths='1,2,8,32,33'] = process.argv.slice(2);
isolated();
assert(['crowser','blood','chrome'].includes(engine));
assert(output && !existsSync(output));
const size = Number(amount);
const slots = widths.split(',').map(Number);
assert(Number.isInteger(size) && size >= 100 && size <= 120000);
assert(slots.length > 0 && slots.length <= 10 && new Set(slots).size === slots.length);
assert(slots.every(n => Number.isInteger(n) && n >= 1 && n <= 128 && n * size <= 4000000));

function source(n) {
  // The returned function reads all bindings after its defining call ends.
  const names = Array.from({length:n}, (_,i) => 'v'+i);
  const declarations = names.map((name,i) => name+'=seed+'+i).join(',');
  return '<!doctype html><title>Closures</title><script>\n' +
    'const stored=[];function make(seed){const '+declarations+
    ';return ()=>'+names.join('+')+'}\n'+
    'function grow(count){while(stored.length<count)stored.push(make(stored.length));return stored.length}\n'+
    'function readAll(){let total=0;for(let i=0;i<stored.length;i++)total+=stored[i]();return total}\n'+
    '</script>';
}
function sum(n, count) {
  const answer = n*count*(count+n-2)/2;
  assert(Number.isSafeInteger(answer));
  return answer;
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
      await tab.navigate(origin+'/idle');
      assert.equal(await tab.evaluate('document.title'),'Idle');
      trial.navigated = read();
      await tab.dispose();
      await delay(150);
      trial.disposed = read();
      const last = trial.samples.at(-1);
      record.trials.push(trial);
      console.log(n,'slots',size,'closures. Anonymous KiB',last.anon,'increase',last.anon-trial.warm.anon);
    } finally {
      await browser.close();
    }
  }
  writeFileSync(output,JSON.stringify(record)+'\n',{flag:'wx'});
} finally {
  await new Promise(resolve=>server.close(resolve));
}
