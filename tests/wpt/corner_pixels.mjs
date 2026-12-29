// Diagnostic capture of the actual and reference images, including failed
// comparisons. Use the Linux isolation wrapper documented in tests/wpt.
// These local HTTP captures do not replace any full-run outcome.
import assert from 'node:assert/strict';
import {isolated} from './transport.mjs';
import {createServer} from 'node:http';
import {readFileSync} from 'node:fs';
import {once} from 'node:events';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {decode} from '../../png.mjs';
import {resolve} from 'node:path';
isolated();
const [bin,...files]=process.argv.slice(2);
const run=promisify(execFile);
const mine=resolve('suite')+'/';
const server=createServer((req,res)=>{
 const name=decodeURIComponent(req.url.split('?')[0]).slice(1);
 const path=resolve('suite',name);
 if(!path.startsWith(mine)){res.writeHead(404);res.end();return;}
 const ext=name.split('.').at(-1);
 const mime=({png:'image/png',svg:'image/svg+xml',xht:'application/xhtml+xml',css:'text/css',js:'text/javascript',ttf:'font/ttf'})[ext]||'text/html';
 try{const bytes=readFileSync(path);res.writeHead(200,{'Content-Type':mime,'Content-Length':bytes.length});res.end(bytes)}catch{res.writeHead(404);res.end()}
});
server.listen(0,'127.0.0.1');await once(server,'listening');
const base='http://127.0.0.1:'+server.address().port+'/';
async function shot(url) {
 const r=await run(bin,['screenshot',url,'--viewport','800x600','--timeout','10000','--animations','run'],{encoding:'buffer',timeout:14000,maxBuffer:4194304});
 return decode(r.stdout);
}
const cases=JSON.parse(readFileSync('list.json','utf8')).tests
  .filter(x=>x.id.startsWith('css/css-borders/corner-shape/render-corner-shape.html?'));
assert.equal(cases.length,113);
let next=0;
async function check(){
 while(next<cases.length) {
  const i=next++,t=cases[i];
  if(files.length&&!files.includes(String(i)))continue;
  const url=new URL(t.refs[0][0],base);
  assert.equal(url.origin,new URL(base).origin);
  assert.equal(t.refs[0][1],'==');
  const left=await shot(base+t.id),right=await shot(url.href);
  let actual=0,reference=0,delta=0,pixels=0,top=600,bottom=0,xmin=800,xmax=0;
  for(let j=0;j<left.data.length;j+=4){
    const a=left.data.readUInt32BE(j),b=right.data.readUInt32BE(j);
    if(a!==0xffffffff)actual++;
    if(b!==0xffffffff)reference++;
    if(a!==b){
      pixels++;
      const x=j/4%800,y=Math.floor(j/3200);
      top=Math.min(top,y);bottom=Math.max(bottom,y);
      xmin=Math.min(xmin,x);xmax=Math.max(xmax,x);
      for(let k=0;k<4;k++)delta=Math.max(delta,Math.abs(left.data[j+k]-right.data[j+k]));
    }
  }
  const [[min,max],[low,high]]=t.fuzzy[0][1];
  const ok=!pixels||pixels>=low&&pixels<=high&&delta>=min&&delta<=max;
  console.log(JSON.stringify({i,actual,reference,pixels,delta,box:[xmin,top,xmax,bottom],ok,id:t.id}));
 }
}
try{await Promise.all([check(),check()]);}finally{server.close()}
