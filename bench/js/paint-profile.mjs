// Profile one owned browser after navigation, checking every captured frame.
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {existsSync} from 'node:fs';
import {spawn} from 'node:child_process';
import {resolve,dirname} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as wait} from 'node:timers/promises';
import {isolated,launch} from './transport.mjs';
import {page,reference} from './workloads.mjs';

isolated();
const [binary, png, tool, output, task, count, unwind='dwarf,8192'] = process.argv.slice(2);
const n=Number(count), interactive=task==='repaint';
assert(['repaint','capture'].includes(task) && !existsSync(output));
assert(Number.isSafeInteger(n) && n>0);
const {decode}=await import(pathToFileURL(resolve(png)));
const fixture=interactive?page('paint'):'<!doctype html><body style="margin:0;background:#2255aa"><div style="height:240px;background:#eeaa44"></div>';
const server=createServer((req,res)=>{
  res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'});
  res.end(fixture);
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const browser=await launch('crowser',binary);
let profile,stop;
try {
  const tab=await browser.page(640,480);
  await tab.navigate('http://127.0.0.1:'+server.address().port+'/');
  const frame=async(seed)=>{
    if(interactive)assert.deepEqual(await tab.evaluate('runTask('+seed+')'),reference('paint',seed));
    const result=await tab.call('Page.captureScreenshot',{format:'png',fromSurface:true});
    const bytes=Buffer.from(result.data,'base64'),img=decode(bytes);
    assert.equal(img.w,640);assert.equal(img.h,480);
    for(let y=0;y<img.h;y++)for(let x=0;x<img.w;x++){
      const blue=interactive ? (20*(y>>5)+(x>>5)+seed)%2 : y>=240;
      if(img.data.readUInt32BE((y*640+x)*4)!==(blue?0x2255aaff:0xeeaa44ff))
        throw Error('Wrong pixel '+x+','+y+' at '+seed);
    }
    return bytes.length;
  };
  for(let i=0;i<3;i++)await frame(i);
  profile=spawn(resolve(tool),['record','--no-buildid-cache','-e','cpu-clock:u','-F','499',
    '--call-graph',unwind,'-o',resolve(output),'-p',String(browser.pid)],{
    stdio:['ignore','ignore','inherit'],env:{...process.env,LD_LIBRARY_PATH:dirname(resolve(tool))}});
  stop=once(profile,'exit');
  await wait(160);
  assert.equal(profile.exitCode,null);
  let sum=0;
  for(let i=0;i<n;i++)sum+=await frame(3+i);
  assert.deepEqual(tab.errors,[]);
  console.log(n,task,'verified, mean bytes',Math.round(sum/n));
} finally {
  if(profile?.exitCode===null)profile.kill('SIGINT');
  if(stop)await stop;
  await browser.close();
  await new Promise(r=>server.close(r));
}
