// Untimed correctness checks on an already verified archive's CLI.
// All pages are self-contained. No server, remote URL or local file access is required.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {cases, page, reference, expectedRows} from './workloads.mjs';

const [executable, pngFile, version] = process.argv.slice(2);
assert(executable && pngFile && version, 'Pass the CLI, the lab PNG reader and version');
const binary = resolve(executable);
const digest = data => createHash('sha256').update(data).digest('hex');
const fixtures = JSON.parse(readFileSync(new URL('./0.3.0/interactions.json', import.meta.url)));
assert.equal(digest(readFileSync(pngFile)), fixtures.png);
const {decode} = await import(pathToFileURL(resolve(pngFile)));
const run = (...args) => {
  const out = spawnSync(binary, args, {timeout:30000, windowsHide:true, maxBuffer:8*1024*1024});
  assert.equal(out.status, 0, args[0]+' '+String(out.error || out.signal || out.stderr?.toString().slice(-500) || out.stdout?.toString().slice(-500)));
  return out.stdout;
};
assert.equal(run('version').toString().trim(), 'crowser '+version);
const seeds = [1001,1074,1147];
const result = {version, platform:process.platform, arch:process.arch,
  sha256:digest(readFileSync(binary)), seeds, jobs:[], frames:[]};
for (const [id] of cases) {
  const html = page(id);
  console.error('Checking', id);
  // Some Windows checkouts use CRLF. The fixture hashes refer to the LF sources.
  const bytes = html.replaceAll('\r\n','\n');
  assert.equal(digest(bytes), fixtures.jobs.find(j=>j.id===id).fixture);
  const read = ['mount','template','layout','patch'].includes(id);
  const script = JSON.stringify(seeds)+'.map(seed=>[runTask(seed),'+(read?'readRows()':'null')+'])';
  const actual = JSON.parse(run('eval','--html',bytes,'--script',script,'--timeout','20000','--json')).data;
  assert.equal(actual.length, seeds.length);
  let total = 0;
  seeds.forEach((seed,index)=>{
    const value = reference(id, seed);
    // The event listener adds to its retained count until a page is replaced.
    if (id==='events') total += value;
    assert.deepEqual(actual[index][0], id==='events'?total:value, id+' value, seed '+seed);
    if (read) assert.deepEqual(actual[index][1],expectedRows(id,seed),id+' row data, seed '+seed);
  });
  result.jobs.push({id, values:digest(JSON.stringify(actual))});
  if (id !== 'paint') continue;
  for (const [index,seed] of seeds.entries()) {
    const updates = seeds.slice(0,index+1).map(n=>'runTask('+n+')').join(';');
    const capture = run('screenshot','--html',bytes+'<script>'+updates+'</script>',
      '--viewport','640x480','--timeout','20000');
    const {w,h,data} = decode(capture);
    assert.deepEqual([w,h],[640,480]);
    for (let y=0; y<h; y++) {
      for (let x=0; x<w; x++) {
        const tile=(x>>5)+20*(y>>5);
        const expected=(tile+seed)%2?0x2255aaff:0xeeaa44ff;
        if (data.readUInt32BE((y*w+x)*4)!==expected) throw Error('Pixel mismatch at '+[x,y,seed]);
      }
    }
    result.frames.push({seed, width:w, height:h, rgba:digest(data)});
  }
}
console.log(JSON.stringify(result,null,2));
