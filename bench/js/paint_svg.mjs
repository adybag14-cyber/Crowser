// Compare seeked SVG snapshots with independent static scenes.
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
const prefix='<!doctype html><style>body{margin:0}</style><svg width="160" height="90" viewBox="0 0 160 90">';
const target='<rect x="10" y="15" width="20" height="40" fill="red">'+
 '<animate attributeName="width" from="20" to="100" begin="1" dur="4s" fill="freeze"/>'+
 '<animate attributeName="fill" values="red;blue" begin="1s" dur="4s" fill="freeze"/>'+
 '<animate attributeName="x" by="20" begin="1s" dur="4s"/></rect>';
function image(contents,script=''){
 const html=prefix+contents+'</svg>'+script;
 const raw=execFileSync(binary,['screenshot','--html',html,'--viewport','160x90','--timeout','30000'],{maxBuffer:512*1024,timeout:45000});
 const {w,h,data}=decode(raw);
 assert.deepEqual([w,h],[160,90]);
 const sample=(x,y)=>data.subarray((x+y*w)*4,(x+y*w)*4+4).toString('hex');
 const background=sample(0,0);
 let area=0;
 for(let y=0;y<h;y++)for(let x=0;x<w;x++)area+=Number(background!==sample(x,y));
 return {digest:hash(data),area,color:sample(26,22)};
}
for(const [time,x,width,color] of [[0,10,20,'red'],[2,15,40,'rgb(191,0,64)'],[3,20,60,'rgb(128,0,128)'],[5,10,100,'blue'],[9,10,100,'blue']]){
 const script='<script>const s=document.querySelector("svg"); s.pauseAnimations();s.setCurrentTime(10);document.querySelector("rect").getBBox();s.setCurrentTime('+time+');</script>';
 const actual=image(target,script);
 const expected=image('<rect x="'+x+'" y="15" width="'+width+'" height="40" fill="'+color+'"/>');
 assert.equal(expected.area,width*40);
 console.log('t',time,'match',actual.digest===expected.digest,actual.area,expected.area,actual.color,expected.color);
 evidence.cases.push({time,actual,expected});
}
writeFileSync(out,JSON.stringify(evidence)+'\n',{flag:'wx'});
assert.equal(new Set(evidence.cases.map(c=>c.expected.digest)).size,4);
for(const c of evidence.cases)assert.deepEqual(c.actual,c.expected);
