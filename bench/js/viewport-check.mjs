// Compare an ordinary live viewport to a forced, separate layout of the
// same area. Cover both cases eligible for reuse and resource fallbacks.
import {launch,isolated,hash} from './transport.mjs';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
import assert from 'node:assert/strict';

isolated();
const [binary,png] = process.argv.slice(2);
const {decode}=await import(pathToFileURL(resolve(png)));
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});
  res.end('<!doctype html><style>body{margin:0;background:white}main{padding:12px}'+
    'div{height:46px;width:250px;background:#124578;color:white;font:16px sans-serif}'+
    '.large div{width:128px;height:68px}b{display:block}</style>'+
    '<main><div>First line of example text</div><div>Second</div></main>');
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const browser=await launch('crowser',binary);
try {
  const tab=await browser.page(640,480);
  await tab.navigate('http://127.0.0.1:'+server.address().port+'/');
  const changes=[
    ['baseline','void 0'],
    ['inline style','a.style.backgroundColor="#ce4a3c"'],
    ['class','root.className="large"'],
    ['replace text','a.textContent="Updated text with automatic wrapping"'],
    ['repeat label','root.append(a.cloneNode(true))'],
    ['layout and color','a.style.cssText="height:85px;width:310px;color:#000;background:#eecc44"'],
    ['child order','root.prepend(root.lastChild)'],
    ['transformation','a.style.transform="translateX(113px)"'],
    ['replace contents','root.innerHTML="<div><b>New heading</b>Paragraph</div>"'],
    ['canvas','const c=document.createElement("canvas");root.appendChild(c);const t=c.getContext("2d");t.fillStyle="blue";t.fillRect(0,0,100,40)'],
    ['repaint canvas','const t=root.lastChild.getContext("2d");t.fillStyle="orange";t.fillRect(10,8,50,20)'],
    ['vector','root.insertAdjacentHTML("afterbegin",\'<svg width="110" height="70"><rect width="80" height="70" fill="green"/></svg>\')'],
    ['clear','root.replaceChildren()'],
  ];
  let last;
  async function shot(extra){
    const r=await tab.call('Page.captureScreenshot',{format:'png',fromSurface:true,...extra});
    const data=decode(Buffer.from(r.data,'base64'));
    assert.deepEqual([data.w,data.h],[640,480]);
    return data.data;
  }
  for(const [step,run] of changes) {
    await tab.evaluate('(()=>{const root=document.querySelector("main"),a=root.firstElementChild;'+run+';return true})()');
    const direct=await shot({});
    const reference=await shot({clip:{x:0,y:0,width:640,height:480,scale:1}});
    const digest=hash(direct);
    assert.notEqual(digest,last,'unchanged pixels after '+step);
    assert.equal(digest,hash(reference),'viewport differs from clip after '+step);
    assert.equal(digest,hash(await shot({})),'unstable repeated capture after '+step);
    console.log(step,digest.slice(0,14));
    last=digest;
  }
  assert.deepEqual(tab.errors,[]);
  await tab.dispose();
  console.log('Verified',changes.length,'frames including exact clipping and repeated captures');
}finally{
  await browser.close();
  await new Promise(r=>server.close(r));
}
