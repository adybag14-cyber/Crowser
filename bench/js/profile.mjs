// Profile only the browser command. These looped executions are diagnostic.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {resolve} from 'node:path';
import {existsSync} from 'node:fs';
import {isolated} from './transport.mjs';
import {cases, page, reference} from './workloads.mjs';
isolated();
const [binary,id,count,tool,out,unwind='fp']=process.argv.slice(2);
const iterations=Number(count);
assert(cases.some(c=>c[0]===id) && Number.isSafeInteger(iterations) && iterations>0);
assert(!existsSync(out));
const script='(()=>{let value;for(let i=0;i<'+iterations+';i++)value=runTask(1001+i*73);return value})()';
const cmd=[resolve(binary),'eval','--html',page(id),'--script',script,'--json','--timeout','45000'];
const args=['record','--no-buildid-cache','-e','cpu-clock:u','-F','997','-o',resolve(out),
  '--call-graph',unwind,'--',...cmd];
const run=spawnSync(tool,args,{encoding:'utf8',timeout:60000,stdio:['ignore','pipe','inherit']});
assert.equal(run.status,0,String(run.error||run.signal||run.stdout?.slice(0,160)));
const res=JSON.parse(run.stdout);
assert.deepEqual(res.data,reference(id,1001+(iterations-1)*73));
console.log(id,iterations,'calls, last result verified');
