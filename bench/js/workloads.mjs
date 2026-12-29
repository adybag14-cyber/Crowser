// Deterministic script-heavy interactions. The driver owns the expectations.
// A rendered list operation ends with synchronous geometry, not just enqueueing.
export const cases = [
  ['mount', 'Create and lay out 1,000 rows'],
  ['template','Parse and lay out a 1,000-row template'],
  ['patch','Update 100 of 1,000 live rows'],
  ['query','Select and read 500 matching rows'],
  ['events','Dispatch 1,000 bubbling events'],
  ['layout','Restyle and measure 1,000 rows'],
  ['json','Parse and aggregate 10,000 objects'],
  ['models','Build, filter and sort 10,000 records'],
  ['paint','Repaint and capture 300 tiles'],
];

export function record(i) {
  return {index:i, group:i%23, value:((i+3)*173)%7901, active:i%3!==1};
}

// This function is serialized into a fresh page for each workload.
function fixture(kind, makeRecord) {
  const host = document.getElementById('list');
  const n = 1000;
  function build(seed) {
    const fragment=document.createDocumentFragment();
    for(let i=0; i<n; i++) {
      const row=document.createElement('div');
      row.className = i%2===0 ? 'row even':'row';
      row.setAttribute('data-i',String(i));
      row.textContent='Item '+(seed+i);
      fragment.appendChild(row);
    }
    host.replaceChildren(fragment);
  }
  function markup(seed) {
    let html='';
    for(let i=0; i<n; i++)
      html+='<div class="row'+(i%2?'':' even')+'" data-i="'+i+'">Item '+(i+seed)+'</div>';
    host.innerHTML=html;
  }
  function dimensions() {
    const r=host.lastElementChild.getBoundingClientRect();
    return [host.childElementCount,r.y,r.height,r.width,host.offsetHeight];
  }
  if(['query','patch','events','layout'].includes(kind))build(0);
  const rows=Array.from(host.children);
  let score=0;
  if(kind==='events')host.addEventListener('entry',e=>{
    score+=Number(e.target.getAttribute('data-i'))+e.detail;
  });
  const payload=kind==='json'?JSON.stringify(Array.from({length:10000},(_,i)=>makeRecord(i))):'';
  const tiles=[];
  if(kind==='paint') {
    for(let i=0;i<300;i++) {
      const tile=document.createElement('div');
      tile.style.cssText='position:absolute;width:32px;height:32px;left:'+
        ((i%20)*32)+'px;top:'+(Math.floor(i/20)*32)+'px';
      host.appendChild(tile);
      tiles.push(tile);
    }
  }
  // Complete initial layout before measurement of updates.
  void host.offsetHeight;
  self.runTask = function runTask(seed) {
    switch(kind) {
      case 'mount':
        build(seed);
        return dimensions();
      case 'template':
        markup(seed);
        return dimensions();
      case 'patch':
        for(let i=0;i<rows.length;i+=10) {
          rows[i].textContent='Item '+(seed+i);
          rows[i].setAttribute('data-state',String(seed));
        }
        return dimensions();
      case 'query': {
        let value=seed;
        const selected=host.querySelectorAll('.row.even[data-i]');
        for(const el of selected) value+=Number(el.getAttribute('data-i'))+el.textContent.length;
        return [selected.length,value];
      }
      case 'events':
        score=0;
        for(const row of rows)row.dispatchEvent(new CustomEvent('entry',{bubbles:true,detail:seed}));
        return score;
      case 'layout': {
        host.className=seed%2?'compact':'';
        const size=dimensions();
        size.push(getComputedStyle(rows[500]).height);
        return size;
      }
      case 'json': {
        const all=JSON.parse(payload);
        const sums=new Array(23).fill(0);
        for(const row of all) if(row.active)sums[row.group]+=row.value+seed;
        return sums;
      }
      case 'models': {
        const all=[];
        for(let i=0;i<10000;i++)all.push(makeRecord(i+seed));
        const selected=all.filter(x=>x.active);
        selected.sort((a,b)=>a.value-b.value||a.index-b.index);
        return [selected.length,selected[25].index,selected[500].index,
                selected.reduce((sum,r,i)=>sum+(i+1)*r.value,0)];
      }
      case 'paint':
        for(let i=0;i<tiles.length;i++)tiles[i].style.backgroundColor=(i+seed)%2?'#2255aa':'#eeaa44';
        return tiles.length;
    }
    throw Error('Unknown workload');
  };
  self.readRows=()=>Array.from(host.children,el=>[el.getAttribute('data-i'),el.textContent,el.getAttribute('data-state')]);
}

export function page(kind) {
  return '<!doctype html><meta charset=utf-8><style>body{margin:0}#list{position:relative;width:480px}'+
    '.row{display:block;box-sizing:border-box;height:18px;font:12px/14px sans-serif}'+
    '#list.compact .row{height:14px}</style><main id="list"></main><script>('+
    fixture.toString()+')('+JSON.stringify(kind)+','+record.toString()+')</script>';
}

export function reference(kind,seed) {
  switch(kind) {
    case 'mount': case 'template': case 'patch': return [1000,17982,18,480,18000];
    case 'layout': return seed%2?[1000,13986,14,480,14000,'14px']:[1000,17982,18,480,18000,'18px'];
    case 'query': {
      let sum=seed;
      for(let i=0;i<1000;i+=2)sum+=i+5+String(i).length;
      return [500,sum];
    }
    case 'events': return 999*500+1000*seed;
    case 'json': {
      const sums=Array(23).fill(0);
      for(let i=0;i<10000;i++)if(i%3!==1)sums[i%23]+=((i+3)*173)%7901+seed;
      return sums;
    }
    case 'models': {
      const rows=Array.from({length:10000},(_,i)=>record(i+seed)).filter(x=>x.active)
        .sort((a,b)=>a.value-b.value||a.index-b.index);
      return [rows.length,rows[25].index,rows[500].index,rows.reduce((sum,r,i)=>sum+(i+1)*r.value,0)];
    }
    case 'paint': return 300;
    default: throw Error('Unknown workload');
  }
}

export function expectedRows(kind,seed) {
  return Array.from({length:1000},(_,i)=>{
    const updated=kind==='patch' && i%10===0;
    const offset=updated||kind==='mount'||kind==='template'?seed:0;
    return [String(i),'Item '+(i+offset),updated?String(seed):null];
  });
}
