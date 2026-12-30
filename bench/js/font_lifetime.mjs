// Exercise live and rebuilt layout with a single test-only variable font.
// Run in the private loopback namespace used by the other DevTools checks.
import {launch, isolated, hash} from './transport.mjs';
import {once} from 'node:events';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {readFileSync,writeFileSync} from 'node:fs';

isolated();
const [binary, fixture, decoder, output]=process.argv.slice(2);
const {decode}=await import(pathToFileURL(resolve(decoder)));
const font=readFileSync(fixture);
const source=hash(font);
const index=font.indexOf('WIDE');
assert(index>=0 && font.lastIndexOf('WIDE')===index);
font.write('slnt',index,'ascii');

const body='body{margin:0;font-size:100px;line-height:1;color:black;font-synthesis:none}';
const sheet='@font-face{font-family:SheetAngle;src:url(/f.ttf);font-style:oblique -.5deg 0deg}';
const server=createServer((req,res)=>{
  if(!['/sheet','/script','/f.ttf'].includes(req.url)){res.writeHead(404);res.end();return}
  const markup='<!doctype html><style>'+body+(req.url==='/sheet'?sheet:'')+'</style><body></body>';
  res.writeHead(200,{'Content-Type':req.url==='/f.ttf'?'font/ttf':'text/html; charset=utf-8',
                     'Cache-Control':'no-store'});
  res.end(req.url==='/f.ttf'?font:markup);
});
await once(server.listen(0,'127.0.0.1'),'listening');
const origin='http://127.0.0.1:'+server.address().port;

function rows(){
  const names=location.pathname==='/sheet'?['SheetAngle','DynamicAngle']:['DynamicAngle'];
  for(const family of names){
    const p=document.createElement('div');
    p.style.fontFamily=family;
    for(const style of ['normal','oblique -1deg','oblique 1deg','italic','oblique -.25deg','normal']){
      const span=document.createElement('span');
      span.style.fontStyle=style;
      if(p.children.length===5)span.style.fontVariationSettings="'slnt' 1";
      span.textContent='A';
      p.appendChild(span);
    }
    document.body.appendChild(p);
  }
  return document.querySelectorAll('span').length;
}

const report={source,driver:hash(readFileSync(new URL(import.meta.url))),pages:[]};
const angles=[35,60,35,35,48,85];
const variants={viewport:{},expanded:{captureBeyondViewport:true},
  clip:{clip:{x:0,y:0,width:602,height:200,scale:1}}};
async function capture(tab,options,count){
  const data=(await tab.call('Page.captureScreenshot',{format:'png',...options},45000)).data;
  const {w,h,data:pixels}=decode(Buffer.from(data,'base64'));
  assert(w>=602 && h>=count*100);
  const lines=[];
  for(let i=0;i<count;i++){
    const line=[];
    for(let j=0;j<6;j++){
      let right=0;
      for(let x=0;x<100;x++){
        if(pixels[((i*100+40)*w+j*100+x)*4]<128)right=x+1;
      }
      line.push(right);
    }
    lines.push(line);
  }
  return lines;
}

try{
  const b=await launch('crowser',binary);
  report.browser=b.identity;
  try{
    const second=await b.page(610,208);
    await second.navigate(origin+'/script',60000);
    await second.evaluate('('+rows.toString()+')()');
    const untouched=await capture(second,{},1);
    assert.notDeepEqual(untouched[0],angles);
    for(const [path,count] of [['/script',1],['/sheet',2]]){
      const tab=await b.page(610,208);
      await tab.navigate(origin+path,60000);
      assert.equal(await tab.evaluate('('+rows.toString()+')()'),count*6);
      const page={path,checks:[]};
      report.pages.push(page);
      const loaded=await tab.evaluate('(async()=>{globalThis.face=new FontFace("DynamicAngle","url(/f.ttf)",'+
        '{style:"oblique -.5deg 0deg"});document.fonts.add(face);await face.load();return face.status})()',true,45000);
      assert.equal(loaded,'loaded');
      for(const [step,member] of [['added',true],['deleted',false],['readded',true],['cleared',false]]){
        if(step==='deleted')assert.equal(await tab.evaluate('document.fonts.delete(face)'),true);
        if(step==='readded')await tab.evaluate('document.fonts.add(face);true');
        if(step==='cleared')await tab.evaluate('document.fonts.clear();true');
        for(const [kind,options] of Object.entries(variants)){
          const output=await capture(tab,options,count);
          if(count===2)assert.deepEqual(output[0],angles);
          assert.deepEqual(output.at(-1),member?angles:untouched[0],path+' '+step+' '+kind+' '+JSON.stringify(output));
          page.checks.push({step,kind,output});
        }
        assert.deepEqual(await capture(second,{},1),untouched);
      }
      assert.deepEqual(tab.errors,[]);
      await tab.dispose();
    }
    assert.deepEqual(second.errors,[]);
    await second.dispose();
    writeFileSync(output,JSON.stringify(report,null,2)+'\n',{flag:'wx'});
    console.log(report.browser.product,'24 captures, 8 sibling checks');
  }finally{await b.close()}
}finally{await new Promise(resolve=>server.close(resolve))}
