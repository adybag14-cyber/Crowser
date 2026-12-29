// Repeated work in one target, measured from a separate Node process.
// Only the Crowser process is sampled. Each trial gets a fresh process.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createServer} from 'node:http';
import {cpus} from 'node:os';
import {join} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {isolated, launch, hash} from './transport.mjs';
import {page, reference, expectedRows} from './workloads.mjs';

isolated();
const [binary, bundles, destination, reps='3', pattern='.'] = process.argv.slice(2);
const runs = Number(reps);
assert(Number.isSafeInteger(runs) && runs > 0 && runs <= 10 && !existsSync(destination));
const manifest = JSON.parse(readFileSync(join(bundles,'manifest.json')));
assert.deepEqual(manifest.entries.map(m=>m.id), ['react','preact','vue','svelte']);
const files = new Map([['/idle',Buffer.from('<!doctype html><title>idle</title>')]]);
for (const kind of ['mount','template']) files.set('/'+kind,Buffer.from(page(kind)));
for (const entry of manifest.entries) {
  for (const [name,key] of [['app.js','script'],['index.html','html']]) {
    const bytes = readFileSync(join(bundles,entry.id,name));
    assert.equal(hash(bytes),entry[key]);
    files.set('/'+entry.id+'/'+name,bytes);
  }
}
const server = createServer((req,res)=>{
  const file=files.get(req.url);
  if (!file) { res.writeHead(404); res.end(); return; }
  const type = req.url.endsWith('.js')?'text/javascript':'text/html; charset=utf-8';
  res.writeHead(200,{'Content-Type':type,'Content-Length':file.length,'Cache-Control':'no-store'});
  res.end(file);
});
await once(server.listen(0,'127.0.0.1'),'listening');
const origin = 'http://127.0.0.1:'+server.address().port;

function memory(pid) {
  const status=readFileSync('/proc/'+pid+'/status','utf8');
  const read = key => Number(status.match(new RegExp('^'+key+':\\s+(\\d+) kB','m'))[1]);
  const values = {rss:read('VmRSS'),peak:read('VmHWM'),anon:read('RssAnon')};
  assert(values.rss>0 && values.anon>0 && values.peak>=values.rss);
  return values;
}

function expected(op,seed) {
  const rows=[];
  for(let i=0;i<1000;i++) {
    const key = op==='move'?(i+seed)%1000:i;
    if (op==='filter' && (key+seed)%3===0) continue;
    const patch = op==='update' && key%10===0;
    rows.push([String(key),((key%7===0)!==patch)?'hot':'row',String(key),
      patch?'Batch '+seed+' part '+key:'Part '+key,String(patch?(seed+key)%101:key*31%97)]);
  }
  return rows;
}

const sources=Object.fromEntries(['memory','transport','workloads'].map(name=>
  [name,hash(readFileSync(new URL(name+'.mjs', import.meta.url)))]));
const record = {utc:new Date().toISOString(),node:process.version,arch:process.arch,cpu:cpus()[0].model,
  units:'KiB',sources,manifest,runs,pages:Object.fromEntries([...files].map(([k,v])=>[k,hash(v)])),trials:[]};
const kinds = ['mount','template',...manifest.entries.map(m=>m.id)].filter(k=>new RegExp(pattern).test(k));
assert(kinds.length);

async function run(kind,trial) {
  const browser = await launch('crowser', binary);
  try {
    if (record.browser) assert.deepEqual(browser.identity,record.browser);
    else record.browser = browser.identity;
    const read = () => memory(browser.pid);
    const list = kind==='mount'||kind==='template';
    const tab = await browser.page(800,600);
    const data = {kind,trial,empty:read(), samples:[]};
    await tab.navigate(origin+'/'+kind+(list?'':'/index.html'),30000);
    if (list) assert.equal(await tab.evaluate('typeof runTask'),'function');
    else assert.deepEqual(await tab.evaluate('readList()'),expected('initial',0));
    data.loaded=read();
    for(let i=0;i<(list?96:8);i++) {
      const seed=3001+trial*977+i*73;
      for(const op of list?[kind]:['update','move','filter','restore']) {
        const rows=list?expectedRows(kind,seed):expected(op,seed);
        const geometry=list?reference(kind,seed):[rows.length,rows.length*24,(rows.length-1)*24,24];
        const job=list?'runTask('+seed+')':'showList("'+op+'",'+seed+')';
        const start=process.hrtime.bigint();
        const result=await tab.evaluate(job);
        const ns=Number(process.hrtime.bigint()-start);
        assert.deepEqual(result,geometry,kind+' '+op+' geometry');
        assert.deepEqual(await tab.evaluate(list?'readRows()':'readList()'),rows,kind+' '+op+' output');
        assert.deepEqual(tab.errors,[]);
        data.samples.push({op,seed,ns,...read()});
      }
    }
    await tab.navigate(origin+'/idle');
    assert.equal(await tab.evaluate('document.title'),'idle');
    data.navigated=read();
    await tab.dispose();
    await delay(150);
    data.disposed=read();
    const last = data.samples.at(-1);
    console.log(kind,trial,'loaded',data.loaded.rss,'last',last.rss,'peak',last.peak,'after close',data.disposed.rss);
    return data;
  } finally { await browser.close(); }
}

try {
  for(let trial=0;trial<runs;trial++) {
    for(let offset=0;offset<kinds.length;offset++) {
      const kind=kinds[(offset+trial)%kinds.length];
      record.trials.push(await run(kind,trial));
    }
  }
  writeFileSync(destination,JSON.stringify(record)+'\n',{flag:'wx'});
} finally { await new Promise(resolve=>server.close(resolve)); }
