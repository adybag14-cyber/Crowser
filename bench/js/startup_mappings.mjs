// Linux only. Use fresh, identical copies on an isolated tmpfs.
import {launch} from './transport.mjs';
import {readFileSync, readlinkSync, writeFileSync} from 'node:fs';
import {setTimeout as delay} from 'node:timers/promises';
import assert from 'node:assert/strict';

const [stable,earlier,later,output] = process.argv.slice(2);
const order = [[0,1,2],[2,1,0],[1,0,2],[2,0,1],[1,2,0],[0,2,1]];
const paths = [stable,earlier,later];

function sample(pid) {
  const root='/proc/'+pid+'/';
  const status=readFileSync(root+'status','utf8');
  assert.equal(+status.match(/^PPid:\s+(\d+)/m)[1],process.pid);
  const own=readlinkSync(root+'exe');
  const values={};
  let kind;
  for(const line of readFileSync(root+'smaps','utf8').split('\n')){
    const region=line.match(/^[a-f0-9]+-[a-f0-9]+\s+([-rwxps]+)\s+\S+\s+\S+\s+\d+\s*(.*)$/);
    if(region) {
      const [,mode,file]=region;
      kind=file===own ? (mode.includes('x')?'code':mode.includes('w')?'writable':'data')
        : (file.startsWith('/')?'library':'other');
      values[kind]??={Pss:0,Rss:0,Anonymous:0};
      continue;
    }
    const info=line.match(/^(Pss|Rss|Anonymous):\s+(\d+) kB/);
    if(info)values[kind][info[1]]+=+info[2];
  }
  const sum=k=>Object.values(values).reduce((s,v)=>s+v[k],0);
  assert(values.code.Pss>0 && values.data.Pss>0);
  assert(sum('Pss')>0 && sum('Pss')<=sum('Rss'));
  return {values,rss:sum('Rss'),pss:sum('Pss'),anon:sum('Anonymous')};
}

const frames=[],ids={};
for(const [round,sequence] of order.entries()){
  for(const which of sequence) {
    const browser=await launch('crowser',paths[which]);
    try{
      if(ids[which])assert.deepEqual(ids[which],browser.identity);
      ids[which]=browser.identity;
      const tab=await browser.page(800,600);
      const empty=sample(browser.pid);
      const result=await tab.evaluate(
        '(()=>{document.body.innerHTML="<p style=\\"font:16px/28px sans-serif\\">Hello</p>";'+
        'const p=document.body.firstChild;return [p.textContent,p.getBoundingClientRect().height]})()');
      assert.deepEqual(result,['Hello',28]);
      const text=sample(browser.pid);
      const shot=await tab.call('Page.captureScreenshot',{format:'png'},30000);
      const png=Buffer.from(shot.data,'base64');
      assert.equal(png.toString('ascii',1,4),'PNG');
      assert(png.readUInt32BE(16)===800 && png.readUInt32BE(20)===600);
      assert.deepEqual(tab.errors,[]);
      const image=sample(browser.pid);
      await tab.dispose();
      await delay(150);
      const disposed=sample(browser.pid);
      frames.push({which,round,empty,text,image,disposed});
      console.log(round,which,empty.pss,empty.anon,image.pss,disposed.pss);
    }finally{await browser.close()}
  }
}
writeFileSync(output,JSON.stringify({order,ids,frames},null,2)+'\n',{flag:'wx'});
