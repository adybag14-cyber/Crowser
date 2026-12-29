// Linux process-tree measurements from the isolated benchmark driver.
// Sample the renderer, browser and any other live descendants. A process
// can exit during a snapshot. Retry membership changes without combining
// observations from different samples.
import {readFileSync,readdirSync} from 'node:fs';
import assert from 'node:assert/strict';

function info(pid) {
  const raw=readFileSync('/proc/'+pid+'/stat','utf8');
  const fields=raw.slice(raw.lastIndexOf(')')+2).split(' ');
  return {pid,parent:Number(fields[1]),state:fields[0],start:fields[19]};
}

function descendants(root) {
  const members=[info(root)];
  if (members[0].state==='Z') throw Error('Browser process ended');
  for(let i=0;i<members.length;i++) {
    const process=members[i], tasks='/proc/'+process.pid+'/task';
    const children=new Set();
    for(const tid of readdirSync(tasks)) {
      const ids=readFileSync(tasks+'/'+tid+'/children','utf8').trim();
      if(ids) for(const id of ids.split(/\s+/))children.add(Number(id));
    }
    for(const id of children) {
      const child=info(id);
      if(child.parent!==process.pid) return null;
      if(child.state!=='Z' && !members.some(p=>p.pid===id))members.push(child);
    }
  }
  return members.sort((a,b)=>a.pid-b.pid);
}

function sample(root) {
  const before=descendants(root);
  if(!before)return null;
  const row={processes:before.length,rss:0,pss:0,anon:0,private:0,rootRSS:0};
  for(const {pid} of before) {
    const raw=readFileSync('/proc/'+pid+'/smaps_rollup','utf8');
    if(!raw.trim())return null;
    const value=key=>Number(raw.match(new RegExp('^'+key+':\\s+(\\d+) kB','m'))[1]);
    const rss=value('Rss');
    row.rss+=rss;
    row.pss+=value('Pss');
    row.anon+=value('Anonymous');
    row.private+=value('Private_Clean')+value('Private_Dirty');
    if(pid===root)row.rootRSS=rss;
  }
  const after=descendants(root);
  if(!after || after.length!==before.length ||
     before.some(({pid,start},i)=>pid!==after[i].pid||start!==after[i].start))return null;
  assert(row.pss>0 && row.pss<=row.rss && row.rss>=row.rootRSS && row.rootRSS>0);
  return row;
}

export function sampler(root) {
  // Prevent accidental use on a process outside the private benchmark job.
  assert(process.getuid()!==0 && info(root).parent===process.pid);
  let peak=0,peakPSS=0;
  return () => {
    for(let attempts=0;attempts<8;attempts++) {
      try {
        const row=sample(root);
        if(!row)continue;
        peak=Math.max(row.rss,peak);
        peakPSS=Math.max(row.pss,peakPSS);
        return {...row,peak,peakPSS};
      }catch(error){
        if(!['ENOENT','ESRCH'].includes(error.code))throw error;
      }
    }
    throw Error('Unable to sample a stable browser process tree');
  };
}
