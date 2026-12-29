// Expected outputs and app grouping adapted from Blood's tests/apps/run.mjs (MIT).
// Use the upstream server, lockfiles and generated routes. No script injected
// by the runner writes to the page or supplies missing application state.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync,existsSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {isDeepStrictEqual} from 'node:util';
import {setTimeout as delay} from 'node:timers/promises';
import {hash, isolated, launch} from './transport.mjs';

const [name,binary,folder,output,filter] = process.argv.slice(2);
assert(name && binary && folder && output && !existsSync(output),'apps.mjs NAME BINARY FIXTURE_DIRECTORY FRESH_OUTPUT [PATTERN]');
isolated();
const lab=resolve(folder);
process.env.BB_LAB=join(lab,'scratch');
const read = name=>JSON.parse(readFileSync(join(lab,'scratch',name),'utf8'));
const {serve}=await import(pathToFileURL(join(lab,'test-source/lab/server.mjs')));
const web=await serve({tmp:join(lab,'scratch/script-apps')});
const families={react:'React 19',vue:'Vue 3',preact:'Preact',svelte:'Svelte 5',
  solid:'Solid',lit:'Lit',jquery:'jQuery',alpine:'Alpine',angular:'Angular',
  astro:'Astro',next:'Next.js',nuxt:'Nuxt',htmx:'htmx'};

async function cases() {
  const articles=await Promise.all([1,2].map(async n=>{
    const res=await fetch(web.origin+'/api/posts?limit=6&page='+n);
    const posts=(await res.json()).items;
    assert.equal(posts.length,6);
    return posts;
  }));
  const journal=read('corpus/apps/index.json').pages.map(p=>{
    const [,key,tab]=p.id.split('/');
    const expected=articles[Number(tab==='older')].map(({title,body,author},i)=>
      key==='htmx'?tab+' item '+(i+1):title+body+(['astro','next'].includes(key)?'':author));
    return {...p,group:families[key],expected,selector:'article'};
  });
  const extra=read('script-apps/index.json').map(p=>({width:1280,height:720,...p}));
  const list=[...journal,...extra];
  assert.equal(journal.length,26);
  assert.equal(extra.length,66);
  assert.equal(new Set(list.map(p=>p.id)).size,92);
  assert(list.every(p=>p.group && p.expected?.length && p.selector));
  return filter ? list.filter(p=>new RegExp(filter).test(p.id)):list;
}

let browser;
const result={
  browser:name, source:'7930f96fe879378198cea02b83ea434246986418', rows:[],
  scripts:['transport.mjs','apps.mjs'].map(file=>hash(readFileSync(new URL(file,import.meta.url)))),
  manifests:['corpus/apps/index.json','script-apps/index.json'].map(file=>hash(readFileSync(join(lab,'scratch',file)))),
  locks:['corpus/apps','apps'].map(dir=>hash(readFileSync(join(lab,'test-source',dir,'package-lock.json')))),
};
try {
  const list=await cases();
  assert(list.length);
  for(const spec of list) {
    if(!browser?.alive()) {
      if(browser) await browser.close();
      browser=await launch(name,binary);
      result.identity=browser.identity;
    }
    const row={id:spec.id,group:spec.group,expected:spec.expected,errors:[],text:[],pass:false};
    let page;
    try {
      page=await browser.page(spec.width,spec.height);
      await page.navigate(web.url(spec));
      // Include asynchronous mounting and effects. Poll strictly for the
      // full array and require it to stay correct after a quiet interval.
      const query='Array.from(document.querySelectorAll('+JSON.stringify(spec.selector)+'), n=>n.textContent)';
      const deadline=performance.now()+5000;
      do {
        row.text=await page.evaluate(query);
        if(isDeepStrictEqual(row.text,row.expected)) {
          await delay(350);
          row.text=await page.evaluate(query);
          if(isDeepStrictEqual(row.text,row.expected))break;
        }
        await delay(50);
      } while(performance.now()<deadline);
      row.errors=page.errors.slice();
      row.pass=!row.errors.length && isDeepStrictEqual(row.text,row.expected);
    } catch(e) {
      row.errors.push(String(e.message || e).slice(0,250));
    } finally {
      if(page) try {await page.dispose();} catch(e) {
        row.pass=false;
        row.errors.push('Close: '+String(e.message).slice(0,120));
        await browser.close();
      }
    }
    console.log(row.pass?'ok':'FAIL',spec.id,(row.errors[0] || (row.pass?'':JSON.stringify(row.text))).slice(0,164));
    result.rows.push(row);
  }
  result.passed=result.rows.filter(row=>row.pass).length;
  console.log(name,result.passed+'/'+list.length);
  writeFileSync(output,JSON.stringify(result,null,2)+'\n',{flag:'wx'});
} finally {
  if (browser) await browser.close();
  await web.close();
}
