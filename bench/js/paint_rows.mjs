// Compare each updated document pixel-for-pixel with a fresh render.
import {execFileSync} from 'node:child_process';
import {hash,isolated} from './transport.mjs';
import assert from 'node:assert/strict';
import {writeFileSync,readFileSync} from 'node:fs';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
isolated();
const [binary,png,out]=process.argv.slice(2);
const {decode}=await import(pathToFileURL(resolve(png)));
const evidence={codec:hash(readFileSync(png)),driver:hash(readFileSync(new URL(import.meta.url))),binary:hash(readFileSync(binary)),cases:[]};
function output(html){
 const raw=execFileSync(binary,['screenshot','--html',html,'--viewport','360x300','--timeout','30000'],{maxBuffer:2*1024*1024,timeout:45000});
 const {w,h,data}=decode(raw);
 assert.deepEqual([w,h],[360,300]);
 const colors=new Set();
 for(let i=0;i<data.length;i+=4)colors.add(data.subarray(i,i+3).join(','));
 assert(colors.size>8 && colors.has("150,201,235"));
 return hash(data);
}
const cases=['','white-space:nowrap','direction:rtl','writing-mode:vertical-lr','display:flex;flex-direction:column','text-align:center'];
for(const variant of cases){
 const style='<!doctype html><meta charset="utf-8"><style>body{margin:0;font:16px/24px monospace}main{width:245px}div{background:#ddd;'+variant+'}.hot{background:rgb(150,201,235)}b{margin:0 5px}span{padding:0 2%}i{color:#147}</style><main>';
 const rows=changed=>Array.from({length:9},(_,i)=>'<div'+(changed&&i%4===0?' class="hot"':'')+'><b>#'+(i+1)+'</b><span><i>'+(changed&&i%4===0?'lengthy text inside the box '+(i+1):'short')+'</i></span></div>').join('')+'</main>';
 const update='<script>const e=document.querySelector("main"); void e.offsetWidth; for(let i=0;i<9;i+=4){let v=e.children[i];v.className="hot";const t=v.querySelector("i"),s="lengthy text inside the box "+(i+1);if(i===4)t.firstChild.data=s;else t.textContent=s}void e.offsetHeight;</script>';
 const left=output(style+rows(false)+update);
 const right=output(style+rows(true));
 console.log(variant||'normal',left===right,left.slice(0,12),right.slice(0,12));
 evidence.cases.push({variant,left,right});
}
writeFileSync(out,JSON.stringify(evidence)+'\n',{flag:'wx'});
assert(evidence.cases.every(x=>x.left===x.right));
