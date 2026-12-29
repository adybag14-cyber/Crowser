// Diagnostic for long-lived pages. Record process memory and per-operation
// elapsed time. Use separate runs for each browser and DOM construction path.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
import {isolated, launch, hash} from './transport.mjs';
import {page, expectedRows, reference} from './workloads.mjs';

const [binary, kind, out, count='48'] = process.argv.slice(2);
isolated();
const runs = Number(count);
assert(['mount','template'].includes(kind));
assert(Number.isInteger(runs) && runs >= 8 && runs <= 128);
const html = Buffer.from(page(kind));
const server = createServer((req, res) => {
  res.writeHead(200, {'Content-Type':'text/html; charset=utf-8', 'Content-Length':html.length});
  res.end(html);
});
server.listen(0, '127.0.0.1');
await once(server, 'listening');
let browser;
try {
  browser = await launch('crowser', binary);
  const target = await browser.page(640,480);
  await target.navigate('http://127.0.0.1:'+server.address().port+'/');
  assert.equal(await target.evaluate('typeof runTask'), 'function');
  const readRss = () => Number(readFileSync('/proc/'+browser.pid+'/status','utf8').match(/^VmRSS:\s+(\d+) kB/m)[1]);
  const rows = [];
  const initialKiB = readRss();
  for (let i=0; i<runs; ++i) {
    const seed = 3001 + i*73;
    const start = process.hrtime.bigint();
    const value = await target.evaluate('runTask('+seed+')');
    const ns = Number(process.hrtime.bigint() - start);
    assert.deepEqual(value,reference(kind, seed));
    assert.deepEqual(await target.evaluate('readRows()'),expectedRows(kind,seed));
    assert.deepEqual(target.errors,[]);
    rows.push({seed,ns,rssKiB:readRss()});
  }
  const sources = Object.fromEntries(['replacement','transport','workloads'].map(name =>
    [name,hash(readFileSync(new URL(name+'.mjs',import.meta.url)))]));
  const result = {kind, runs, browser:browser.identity, html:hash(html), initialKiB, rows,
    utc:new Date().toISOString(), node:process.version, sources};
  writeFileSync(out,JSON.stringify(result)+'\n',{flag:'wx'});
  const mean = group => Math.round(group.reduce((sum, r)=>sum+r.ns,0)/group.length/1000)/1000;
  console.log(kind,runs,'verified, initial and last KiB',initialKiB,rows.at(-1).rssKiB,
    'first and last four mean ms',mean(rows.slice(0,4)),mean(rows.slice(-4)));
} finally {
  if (browser) await browser.close();
  await new Promise(resolve=>server.close(resolve));
}
