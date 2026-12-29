// Run a copy of this generator in the pinned upstream script-build directory.
// Compiled library bundles stay in the lab. Only their identities enter reports.
import {build} from 'esbuild';
import {compile} from 'svelte/compiler';
import {createHash} from 'node:crypto';
import {readFileSync,mkdirSync,writeFileSync} from 'node:fs';
import {join,resolve} from 'node:path';
import assert from 'node:assert/strict';

const lock=readFileSync('package-lock.json');
const sha=b=>createHash('sha256').update(b).digest('hex');
assert.equal(sha(lock),'8bcf0d28fdcdf0b14db14d86820f68842e34886bc3af8600ba8bd1451ce17f6b');
const versions=JSON.parse(lock).packages;
const out=resolve('..','rendering');
mkdirSync(out,{recursive:true});
const manifest={lock:sha(lock),generator:sha(readFileSync(new URL(import.meta.url))),entries:[]};
const root=`const el=document.getElementById("root");`;
const implementations={
  react:`
    import React from 'react';
    import {createRoot} from 'react-dom/client';
    import {flushSync} from 'react-dom';
    const tree=createRoot(el);
    function List({rows}){
      return rows.map(r=><div key={r.id} data-row={r.id} className={r.active?'hot':'row'}>
        <b>{r.id}</b><span>{r.label}</span><i>{r.qty}</i>
      </div>);
    }
    function commit(rows){ flushSync(()=>tree.render(<List rows={rows}/>)); }`,
  preact:`
    import {h,render} from 'preact';
    function commit(rows){render(rows.map(r=>h('div',{key:r.id,'data-row':r.id,class:r.active?'hot':'row'},
        h('b',null,r.id),h('span',null,r.label),h('i',null,r.qty))),el)}`,
  vue:`
    import {h,render,Fragment} from 'vue';
    function commit(rows){render(h(Fragment,null,rows.map(r=>h('div',{key:r.id,'data-row':r.id,class:r.active?'hot':'row'},
        [h('b',null,String(r.id)),h('span',null,r.label),h('i',null,String(r.qty))]))),el)}`,
  svelte:`
    import {mount,flushSync} from 'svelte';
    import List from './RenderList.js';
    const list=mount(List,{target:el});
    function commit(rows){flushSync(()=>list.replace(rows))}`,
};
const svelte=`<script>
  let rows=$state.raw([]);
  export function replace(items){rows=items}
</script>
{#each rows as r (r.id)}<div data-row={r.id} class={r.active?'hot':'row'}><b>{r.id}</b><span>{r.label}</span><i>{r.qty}</i></div>{/each}`;
writeFileSync('RenderList.js',compile(svelte,{filename:'RenderList.svelte'}).js.code);

function workload(render,host) {
  const items=Array.from({length:1000},(_,i)=>({id:i,label:'Part '+i,qty:(i*31)%97,active:i%7===0}));
  function order(kind,seed) {
    if(kind==='update')return items.map((r,i)=>i%10!==0?r:{
      ...r,label:'Batch '+seed+' part '+i,qty:(seed+i)%101,active:!r.active,
    });
    if(kind==='move'){
      const shift=seed%items.length;
      return items.slice(shift).concat(items.slice(0,shift));
    }
    if(kind==='filter')return items.filter(r=>(r.id+seed)%3!==0);
    return items;
  }
  self.showList=function(kind,seed) {
    render(order(kind,seed));
    const last=host.lastElementChild.getBoundingClientRect();
    return [host.childElementCount,host.offsetHeight,last.y,last.height];
  };
  self.readList=()=>Array.from(host.children,n=>[
    n.getAttribute('data-row'),n.className,n.children[0].textContent,
    n.children[1].textContent,n.children[2].textContent
  ]);
  self.clearList=()=>{render([]);return [host.childElementCount,host.offsetHeight]};
  self.showList('initial',0);
}
const documentSource='<!doctype html><meta charset="utf-8"><style>'+
  'body{margin:0}main{width:560px}main>div{display:block;height:24px;line-height:24px;white-space:nowrap}'+
  '.hot{background:#bfd6f9}.row{background:#fafafa}b,i,span{margin:0 6px}'+
  '</style><main id="root"></main><script src="./app.js"></script>';
for(const [id,source] of Object.entries(implementations)) {
  const folder=join(out,id);
  mkdirSync(folder,{recursive:true});
  const filename=join(folder,'app.js');
  const contents=[root,source,'('+workload.toString()+')(commit,el);'].join('\n');
  await build({stdin:{contents,loader:'jsx',sourcefile:id+'.jsx',resolveDir:process.cwd()},
    platform:'browser',format:'iife',bundle:true,minify:true,outfile:filename,
    define:{'process.env.NODE_ENV':'"production"',__VUE_OPTIONS_API__:'true',__VUE_PROD_DEVTOOLS__:'false'},
  });
  writeFileSync(join(folder,'index.html'),documentSource);
  const bytes=readFileSync(filename);
  manifest.entries.push({id,version:versions['node_modules/'+id].version,bytes:bytes.length,script:sha(bytes),html:sha(documentSource)});
  console.log(id,bytes.length,sha(bytes));
}
writeFileSync(join(out,'manifest.json'),JSON.stringify(manifest,null,2)+'\n');
