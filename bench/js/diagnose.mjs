// Diagnostic runs aren't scored. Supply the same fixture to the CLI or an
// isolated tab and report script exceptions, network requests and DOM state.
import {launch, isolated} from './transport.mjs';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as delay} from 'node:timers/promises';
const [binary,folder,resource,mode='cdp',label='trace'] = process.argv.slice(2);
isolated();
const lab=resolve(folder);
process.env.BB_LAB=join(lab,'scratch');
const start=performance.now();
const log=(...args)=>console.log(Math.round(performance.now()-start),...args);
const {serve}=await import(pathToFileURL(join(lab,'test-source/lab/server.mjs')));
const web=await serve({tmp:join(lab,'scratch/script-apps'),onRequest(req,u){log('request',u.pathname)}});
const url=web.origin+resource;
const expression='[document.readyState,document.title,document.querySelectorAll("article").length,document.body.textContent.slice(0,170)]';
try {
  if(mode==='cdp'){
    const browser=await launch('crowser',binary);
    try{
      const page=await browser.page(1024,768);
      log('connected',browser.identity.product);
      try {
        await page.navigate(url,30000);
        log('loaded',await page.evaluate(expression));
        await delay(400);
        log('settled',await page.evaluate(expression),page.errors);
      }catch(e){log('failure',e.message,page.errors)}
    }finally{await browser.close()}
  }else{
    const args=['eval',url,'--viewport','1024x768','--script',expression,'--timeout','15000','--json'];
    const cmd=resolve(binary);
    const pref=mode==='perf'?[join(lab,'perf'),'record','--no-buildid-cache','-e','cpu-clock:u','-F','401','-o',join(lab,'scratch',label+'.data'),'--call-graph','fp','--']:[];
    const child=spawn(pref[0]||cmd,[...pref.slice(1),...(pref.length?[cmd]:[]),...args],
      {timeout:32000,killSignal:'SIGTERM',env:{...process.env,LD_LIBRARY_PATH:lab}});
    child.stdout.on('data',s=>log('stdout',s.toString().slice(0,640)));
    child.stderr.on('data',s=>log('stderr',s.toString().slice(0,16384)));
    log('exit',...(await once(child,'exit')));
  }
}finally{await web.close()}
