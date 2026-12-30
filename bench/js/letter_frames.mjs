// A fresh set of processes per comparison, one warm tab per product.
// Set the same font directories for every browser before running.
import {launch} from './transport.mjs';
import {once} from 'node:events';
import {mkdir,writeFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import {performance} from 'node:perf_hooks';
import {join} from 'node:path';
import assert from 'node:assert/strict';

const [old,binary,blood,chrome,folder]=process.argv.slice(2);
const engines=[['previous','crowser',old],['crowser','crowser',binary],
               ['blood','blood',blood],['chrome','chrome',chrome]];
const examples=[
  ['en','ABCDEFGH'],['el','\u0391\u0392\u0393\u0394\u0395\u0396\u0397\u0398'],['ru','\u0414\u0416\u0418\u0419\u041b\u0424\u0426\u042f'],
  ['zh-CN','\u4e2d\u6587\u622a\u56fe\u6d4b\u8bd5\u6c49\u5b57'],['ja','\u3042\u3044\u3046\u3048\u304a\u304b\u304d\u304f'],['ko','\uac00\ub098\ub2e4\ub77c\ub9c8\ubc14\uc0ac\uc544'],
  ['hi','\u0915\u0916\u0917\u0918\u091a\u091b\u091c\u091d'],['bn','\u0995\u0996\u0997\u0998\u099a\u099b\u099c\u099d'],['ta','\u0b95\u0b99\u0b9a\u0b9e\u0b9f\u0ba3\u0ba4\u0ba8'],
  ['ar','\u0627\u0628\u062a\u062b\u062c\u062d\u062e\u062f'],['th','\u0e01\u0e02\u0e04\u0e07\u0e08\u0e09\u0e0a\u0e0b'],['he','\u05d0\u05d1\u05d2\u05d3\u05d4\u05d5\u05d6\u05d7']
];
for(const [,s] of examples)assert.equal(new Set(s).size,8);
const html='<!doctype html><meta charset="utf-8"><style>'+
 'body{margin:0;background:white}div{position:absolute;display:block;width:48px;height:48px;'+
 'overflow:hidden;text-align:center;font:28px/48px sans-serif;color:black}'+
 'b{position:absolute;top:288px;width:480px;height:4px}</style><body>'+
 Array.from({length:60},(_,i)=>'<div style="top:'+48*Math.floor(i/10)+'px;left:'+48*(i%10)+'px"></div>').join('')+'<b></b>';
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','Cache-Control':'no-store'});
  res.end(html);
});
await mkdir(folder);
await once(server.listen(0,'127.0.0.1'),'listening');
const url='http://127.0.0.1:'+server.address().port+'/characters';

function render(lang,text,turn,red){
  document.documentElement.lang=lang;
  const boxes=document.querySelectorAll('div');
  for(let i=0;i<boxes.length;i++) {
    const col=i%10,row=Math.floor(i/10);
    boxes[i].textContent=col===0?'\u0378':col===9?'\u{10FFFF}':text[(turn+row+col-1)%8];
  }
  document.querySelector('b').style.backgroundColor='rgb('+red+', 33, 129)';
  return [boxes.length,boxes[59].getBoundingClientRect().bottom,boxes[1].textContent];
}

const order=[[0,1,3,2],[1,2,0,3],[2,3,1,0],[3,0,2,1]];
const browsers=[], results=[], identities={};
try{
  for(const [id,product,path]of engines) {
    const browser=await launch(product,path);
    const holder={id,browser};
    browsers.push(holder);
    identities[id]=browser.identity;
    const tab=holder.tab=await browser.page(480,292);
    await tab.navigate(url);
  }
  for(let turn=0;turn<14;turn++){
    for(let j=0;j<examples.length;j++){
      const idx=(j+turn)%examples.length;
      const [lang,text]=examples[idx];
      const red=30+turn*examples.length+idx;
      const expr='('+render.toString()+')('+[lang,text,turn,red].map(x=>JSON.stringify(x)).join(',')+')';
      for(const pos of order[(idx+turn)%4]){
        const {id,tab}=browsers[pos];
        const start=performance.now();
        const check=await tab.evaluate(expr,false,30000);
        const png=await tab.call("Page.captureScreenshot",{format:"png"},30000);
        const elapsed=performance.now()-start;
        assert.deepEqual(check,[60,288,text[turn%8]]);
        assert.deepEqual(tab.errors,[]);
        const image=id+'-'+turn+'-'+lang+'.png';
        await writeFile(join(folder,image),Buffer.from(png.data,'base64'),{flag:'wx'});
        results.push({turn,lang,id,image,red,elapsed});
      }
    }
    console.log('Completed round',turn+1,results.length,'captures');
  }
  await writeFile(join(folder,'raw.json'),JSON.stringify({examples,identities,results,order})+'\n',{flag:'wx'});
}finally{
  for(const {browser,tab} of browsers.reverse()){
    try{if(tab)await tab.dispose()}finally{await browser.close()}
  }
  await new Promise(resolve=>server.close(resolve));
}
