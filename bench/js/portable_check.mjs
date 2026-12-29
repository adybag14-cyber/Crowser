// Compare the unmodified CLI output checks across packaged platforms.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {cases, reference, expectedRows} from './workloads.mjs';

const [winPath, muslPath] = process.argv.slice(2);
const windows = JSON.parse(readFileSync(winPath, 'utf8'));
const linux = JSON.parse(readFileSync(muslPath, 'utf8'));
const hash = input => createHash('sha256').update(input).digest('hex');
assert.equal(windows.platform, 'win32');
assert.equal(linux.platform, 'linux');
assert.equal(windows.version, linux.version);
assert.notEqual(windows.sha256, linux.sha256);
const seeds = [1001, 1074, 1147];
const expected = cases.map(([id])=>{
  const rows = ['mount','template','layout','patch'].includes(id);
  const results = seeds.map(seed=>[reference(id,seed),rows?expectedRows(id,seed):null]);
  return {id,values:hash(JSON.stringify(results))};
});
const frames = seeds.map(seed=>{
  // Generate complete tile runs, independently of the per-pixel reader.
  const bytes = Buffer.alloc(640*480*4);
  for(let tile=0;tile<300;tile++) {
    const color = Buffer.from((tile+seed)%2 ? '2255aaff' : 'eeaa44ff', 'hex');
    for(let dy=0;dy<32;dy++) {
      const at = (Math.floor(tile/20)*32*640+dy*640+(tile%20)*32)*4;
      bytes.fill(color,at,at+32*4);
    }
  }
  return {seed,width:640,height:480,rgba:hash(bytes)};
});
for(const run of [windows,linux]) {
  assert.equal(run.arch,'x64');
  assert.match(run.sha256,/^[\da-f]{64}$/);
  assert.deepEqual(run.seeds,seeds);
  assert.deepEqual(run.jobs,expected);
  assert.deepEqual(run.frames,frames);
  console.log(run.platform,run.version,'checked 27 results, 12,000 complete rows and 921,600 pixels');
}
