// Sustained work on one loaded page. Each browser starts a fresh process per
// framework and round. Each cycle updates, moves, filters and restores in situ.
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {readFileSync, writeFileSync, existsSync} from 'node:fs';
import {createServer} from 'node:http';
import {cpus} from 'node:os';
import {join} from 'node:path';
import {isolated, launch, hash} from './transport.mjs';

isolated();
const [prior, crowser, blood, chrome, bundles, output] = process.argv.slice(2);
const paths = {prior, crowser, blood, chrome};
assert(output && !existsSync(output));
const manifest = JSON.parse(readFileSync(join(bundles, 'manifest.json')));
const frameworks = manifest.entries.map(e => e.id);
assert.deepEqual(frameworks, ['react', 'preact', 'vue', 'svelte']);
const files = new Map();
for (const entry of manifest.entries) {
  for (const [file, key] of [['app.js', 'script'], ['index.html', 'html']]) {
    const content = readFileSync(join(bundles, entry.id, file));
    assert.equal(hash(content), entry[key]);
    files.set('/'+entry.id+'/'+file, content);
  }
}
const server = createServer((req, res) => {
  const body = files.get(req.url);
  if (!body) { res.writeHead(404); res.end(); return; }
  const type = req.url.endsWith('.js') ? 'text/javascript' : 'text/html';
  res.writeHead(200, {'Content-Type':type+'; charset=utf-8', 'Content-Length':body.length,
                      'Cache-Control':'no-store'});
  res.end(body);
});
await once(server.listen(0, '127.0.0.1'), 'listening');
const origin = 'http://127.0.0.1:'+server.address().port;

function expected(op, seed) {
  const rows = [];
  for (let i = 0; i < 1000; i++) {
    const key = op === 'move' ? (i + seed) % 1000 : i;
    if (op === 'filter' && (key + seed) % 3 === 0) continue;
    const patch = op === 'update' && key % 10 === 0;
    rows.push([String(key), ((key%7 === 0) !== patch) ? 'hot' : 'row', String(key),
      patch ? 'Batch '+seed+' part '+key : 'Part '+key, String(patch ? (seed+key)%101 : key*31%97)]);
  }
  return rows;
}

// Across each block of four rounds every browser runs in each position and
// follows every other browser once. Rotate the frameworks as well.
const orders = [['prior','crowser','chrome','blood'], ['crowser','blood','prior','chrome'],
                ['blood','chrome','crowser','prior'], ['chrome','prior','blood','crowser']];
const operations = ['update', 'move', 'filter', 'restore'];
const result = {utc:new Date().toISOString(), cpu:cpus()[0].model, node:process.version,
  platform:process.platform, arch:process.arch, manifest, orders, operations,
  driver:hash(readFileSync(new URL(import.meta.url))),
  transport:hash(readFileSync(new URL('./transport.mjs', import.meta.url))),
  rounds:8, cycles:8, warmup:1, browsers:{}, trials:[]};

async function exercise(engine, app, round) {
  const browser = await launch(engine, paths[engine]);
  try {
    if (result.browsers[engine]) assert.deepEqual(result.browsers[engine], browser.identity);
    else result.browsers[engine] = browser.identity;
    const tab = await browser.page(800, 600);
    await tab.navigate(origin+'/'+app+'/index.html', 30000);
    assert.deepEqual(await tab.evaluate('readList()'), expected('initial', 0));
    const samples = [];
    for (let i = -result.warmup; i < result.cycles; ++i) {
      const seed = 3001 + round*977 + i*73;
      const ns = {};
      for (const op of operations) {
        const rows = expected(op, seed);
        const job = 'showList("'+op+'",'+seed+')';
        const start = process.hrtime.bigint();
        const geometry = await tab.evaluate(job);
        ns[op] = Number(process.hrtime.bigint() - start);
        assert.deepEqual(geometry, [rows.length, rows.length*24, (rows.length-1)*24, 24]);
        assert.deepEqual(await tab.evaluate('readList()'), rows);
        assert.deepEqual(tab.errors, []);
      }
      if (i >= 0) samples.push({seed, ns});
    }
    await tab.dispose();
    return {engine, app, round, samples};
  } finally {
    await browser.close();
  }
}

try {
  for (let r = 0; r < result.rounds; r++) {
    for (let offset = 0; offset < frameworks.length; offset++) {
      const app = frameworks[(r + offset) % frameworks.length];
      const order = orders[(r + frameworks.indexOf(app) + Math.floor(r / 4)) % 4];
      for (const engine of order) {
        result.trials.push(await exercise(engine, app, r));
        console.log(result.trials.length, r, app, engine, new Date().toISOString());
      }
    }
  }
  writeFileSync(output, JSON.stringify(result)+'\n', {flag:'wx'});
} finally {
  await new Promise(resolve => server.close(resolve));
}
