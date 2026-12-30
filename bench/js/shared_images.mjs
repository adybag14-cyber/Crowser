// Compare repeated display of one bitmap. All positions are checked,
// including the last one. The generating and checking process is separate.
import {readFileSync,writeFileSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
import assert from 'node:assert/strict';
import {isolated,hash} from './transport.mjs';

isolated();
const [first,second,png,output,n='4']=process.argv.slice(2);
const {encode,decode}=await import(pathToFileURL(resolve(png)));
const data=Buffer.alloc(1024*1024*4);
for(let i=0;i<data.length;i+=4){
  data[i]=19;data[i+1]=101;data[i+2]=151;data[i+3]=255;
}
const url='data:image/png;base64,'+encode({w:1024,h:1024,data}).toString('base64');
const html='<!doctype html><style>body{margin:0}img{position:absolute;width:60px;height:60px}</style>'+
  '<body><img id="source" src="'+url+'"><script>const src=document.getElementById("source");'+
  'for(let i=1;i<20;i++){const img=src.cloneNode(false);img.removeAttribute("id");'+
  'img.style.left=i%5*64+"px";img.style.top=Math.floor(i/5)*64+"px";document.body.appendChild(img)}</script>';
const sample={input:hash(Buffer.from(html)),driver:hash(readFileSync(new URL(import.meta.url))),
              codec:hash(readFileSync(png)),executables:[],trials:[]};
const rounds=Number(n);
assert(Number.isInteger(rounds)&&rounds>=2&&rounds%2===0);
const paths=[first,second];
for(const p of paths){
  const version=execFileSync(p,['version'],{encoding:'utf8'}).trim();
  assert.match(version,/^crowser /);
  sample.executables.push({version,sha256:hash(readFileSync(p))});
}
for(let i=0;i<rounds;i++){
  const row={};
  for(const index of [i%2,1-i%2]){
    const timing='/tmp/bitmap-'+process.pid+'-'+index+'.txt';
    const args=['-f','%M','-o',timing,paths[index],'screenshot','--html',html,
      '--viewport','320x256','--timeout','30000','--wait-function',
      'document.images.length===20&&Array.from(document.images).every(el=>el.complete&&el.naturalWidth===1024)'];
    const start=process.hrtime.bigint();
    const raw=execFileSync('/usr/bin/time',args,{timeout:36000,maxBuffer:1024*1024});
    const elapsed=Number(process.hrtime.bigint()-start);
    const img=decode(raw);
    assert.deepEqual([img.w,img.h],[320,256]);
    for(let k=0;k<20;k++){
      const j=4*((Math.floor(k/5)*64+30)*img.w+k%5*64+30);
      assert.deepEqual([...img.data.subarray(j,j+4)],[19,101,151,255]);
    }
    if(!sample.pixels)sample.pixels=hash(img.data);
    assert.equal(hash(img.data),sample.pixels);
    const peakKiB=Number(readFileSync(timing,'utf8').trim());
    assert(Number.isSafeInteger(peakKiB)&&peakKiB>0);
    row[index===0?'before':'after']={peakKiB,elapsed};
  }
  sample.trials.push(row);
  console.log(i,row.before.peakKiB,row.after.peakKiB);
}
writeFileSync(output,JSON.stringify(sample)+'\n',{flag:'wx'});
