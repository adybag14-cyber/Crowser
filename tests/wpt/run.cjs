// Stock WPT manifest and wptserve, the same reporter and pass criteria for each browser.
const fs = require('node:fs');
const tls = require('node:tls');
const path = require('node:path');
const { spawn, execFile, execFileSync } = require('node:child_process');
const { promisify } = require('node:util');
const { createHash } = require('node:crypto');
const { setTimeout: delay } = require('node:timers/promises');
const run = promisify(execFile);
const cwd = process.cwd();
const [engine, group, name, concurrency = '4', limit = '0', prefix = '', batch = '0'] = process.argv.slice(2);
if (!/^[\w-]+$/.test(name) || !/^[\w-]+$/.test(engine)) throw Error('expected local binary and run name');
if (process.getuid() === 0) throw Error('use an unprivileged test process');
const inputBytes = fs.readFileSync('list.json');
const input = JSON.parse(inputBytes);
const dashboard = input.run === 5112853464612864;
if (dashboard && !['testharness','test262','reftest','crashtest'].includes(group))
  throw Error('This group requires the print or WebDriver executor');
const base = 'results/' + name;
let tests = input.tests.filter(t=>t.kind===group && (prefix==='@secure'?t.scheme==='https':t.id.startsWith(prefix)));
const hash = t => createHash('sha256').update(t.kind + '/' + t.id).digest('hex');
if (+limit) tests = tests.map(t=>({...t,hash:hash(t)})).sort((a,b)=>a.hash.localeCompare(b.hash)).slice(0,+limit);
const prior = new Set();
async function resume() {
  if (dashboard) {
    if (![batch,limit,concurrency].every(x=>/^\d+$/.test(x)&&Number.isSafeInteger(+x))||
        +concurrency<1||+concurrency>64) throw Error('invalid run bounds');
    const digest = data=>createHash('sha256').update(data).digest('hex');
    const selection=digest(inputBytes);
    if (selection!=='e6931b9e9591de9b1d532db2f1baa1276831508f2964be88893190c0b999efc0')
      throw Error('selection differs from the pinned wpt.fyi run');
    const record={run:input.run,pin:input.pin,selection,group,prefix,limit:+limit,concurrency:+concurrency,
      engine,binary:digest(fs.readFileSync(engine==='chromium'?'chrome-headless-shell-linux64/chrome-headless-shell':engine)),
      runner:digest(fs.readFileSync(__filename)),reporter:digest(fs.readFileSync('testharnessreport.js'))};
    const path=base+'.meta.json';
    const bytes=JSON.stringify(record)+'\n';
    if(fs.existsSync(path)){
      if(fs.readFileSync(path,'utf8')!==bytes) throw Error('refusing to mix different runs');
    }else{
      if(fs.existsSync(base+'.jsonl'))throw Error('missing run identity');
      fs.writeFileSync(path,bytes,{flag:'wx'});
    }
  }
  if(fs.existsSync(base+'.jsonl')){
    const expected=new Set(tests.map(t=>t.id));
    const lines=require('node:readline').createInterface({input:fs.createReadStream(base+'.jsonl'),crlfDelay:Infinity});
    for await(const line of lines){
      if(!line)continue;
      const {id}=JSON.parse(line);
      if(dashboard&&(!expected.has(id)||prior.has(id))) throw Error('unexpected or duplicate result '+id);
      prior.add(id);
    }
  }
  tests=tests.filter(t=>!prior.has(t.id));
  if(dashboard&&+batch)tests=tests.slice(0,+batch);
}
const ready = 'window.__crowserReport!=null||typeof add_completion_callback==="undefined"';
const painted = '!document.documentElement||(window.__renderSent||(window.__renderSent=1,document.documentElement.dispatchEvent(new Event("TestRendered",{bubbles:true}))),!/(^| )reftest-wait( |$)/.test(document.documentElement.className))';
const log = fs.openSync(base+'.server.log','a');
const stats = { start: Date.now(), pass: 0, rows: 0 };
let output;
const compact = err => String(err?.message||err).replaceAll(cwd,'<lab>').slice(0,220);
let browser;
function location(t) {
  if (t.id === 'about:blank') return t.id;
  const host=(t.www?'www.':'')+'web-platform.test';
  const h2=t.id.includes('wpt_flags=h2') || t.id.split('?')[0].includes('.h2.');
  return (h2?'https://'+host+':9000/':t.scheme==='https'?'https://'+host+':8443/':'http://'+host+':8000/')+t.id;
}
function loaded(t) {
  if(t.kind==='testharness')return ready;
  try {
    const f = path.resolve('suite',t.id.split(/[?#]/)[0]);
    if (f.startsWith(cwd+'/suite/') && fs.readFileSync(f,'utf8').includes('reftest-wait'))return painted;
  } catch {}
  return null;
}
function budget(t) {
  // Keep the original comparison fixed. Dashboard trials use the default
  // WPT 10 s / 60 s harness timeouts plus three seconds for the bridge.
  if (dashboard) return t.long ? 63000 : 13000;
  return t.long?23000:t.kind==='testharness'?10000:6000;
}
async function chromium(t) {
  const ctx=await browser.newContext({viewport:{width:800,height:600},ignoreHTTPSErrors:false});
  try {
    const page=await ctx.newPage();
    const timeout=budget(t);
    const response=await page.goto(location(t),{timeout,waitUntil:'load'});
    if(response && response.status()>=400)throw Error('HTTP '+response.status());
    const wait=loaded(t);
    if(wait)await page.waitForFunction(wait,null,{timeout,polling:25});
    if(t.kind==='testharness')return await page.evaluate(()=>window.__crowserReport||null);
    await page.waitForFunction(()=>document.fonts.status==='loaded',null,{timeout});
    return await page.screenshot({timeout});
  } finally {await ctx.close().catch(()=>{});}
}
async function native(t) {
  const args=[t.kind==='testharness'?'eval':'screenshot',location(t),'--viewport','800x600','--timeout',String(budget(t)),'--json'];
  const wait=loaded(t);
  if(wait)args.push('--wait-function',wait);
  if(t.kind==='testharness')args.push('--script','window.__crowserReport||null');
  else args.push('--animations','run');
  const env={...process.env,CROWSER_EXTRA_CA_CERTS:path.resolve('suite/tools/certs/cacert.pem')};
  const {stdout}=await run('/usr/bin/prlimit',['--as=1073741824',path.resolve(engine),...args],{timeout:budget(t)+3000,maxBuffer:(dashboard?32:8)*1024*1024,env,killSignal:'SIGKILL'});
  const res=JSON.parse(stdout);
  if(res.status>=400)throw Error('HTTP '+res.status);
  if(t.kind==='testharness'){
    if (!res.data)throw Error('no report: '+(res.notes||[]).slice(0,2).join(' '));
    return res.data;
  }
  return Buffer.from(res.base64,'base64');
}
// Keep the client in control even if a renderer stops servicing the event
// loop or a window hangs while the automation context is being destroyed.
async function deadline(ms, op) {
  let timer;
  const stopped=new Promise((_, reject)=>{
    timer=setTimeout(()=>reject(Error("timeout waiting for renderer")),ms);
  });
  try {return await Promise.race([op,stopped]);}finally{clearTimeout(timer);}
}
const visit=engine==='chromium'? t=>deadline(budget(t)+15000,chromium(t)) : native;
let decode;
async function test(t) {
  const row={id:t.id,pass:false};
  if (dashboard) {
    if (t.h3) return {...row,ms:0,notrun:'Requires HTTP/3 transport'};
    // WPT serves Test262 cases through HTML wrappers with testharness.js.
    if (t.kind==='test262') t={...t,kind:'testharness'};
  }
  const time=Date.now();
  try {
    const res=await visit(t);
    if(t.kind==='testharness'){
      if (!res||typeof res.total!=='number')throw Error('no harness report');
      if(dashboard) {
        if(!Array.isArray(res.subtests)||res.subtests.length!==res.total||
           res.subtests.some(s=>!Array.isArray(s)||s.length!==2||typeof s[0]!=='string'||
             !Number.isInteger(s[1])||s[1]<0||s[1]>4)||
           res.subtests.filter(s=>s[1]===0).length!==res.passed)
          throw Error('Invalid named subtest report');
        row.subtests=res.subtests;
      }
      row.total=res.total;
      row.passed=res.passed;
      row.status=res.status;
      if (res.message)row.message=String(res.message).slice(0,240);
      if(res.failures?.length)row.failures=res.failures;
      row.pass=res.status===0&&res.total>0&&res.total===res.passed;
    } else if(t.kind==='reftest'){
      const checks=[];
      const actual=decode(res);
      if(!actual.data||actual.w!==800||actual.h!==600)throw Error('invalid screenshot dimensions');
      for(const [url,operator] of t.refs){
        const refUrl=new URL(url,location(t));
        const id=url==='about:blank'?url:refUrl.pathname.slice(1)+refUrl.search+refUrl.hash;
        const reference=await visit({...t,id});
        const expected=decode(reference);
        if(expected.w!==actual.w||expected.h!==actual.h)throw Error('reference dimensions differ');
        let delta=0,pixels=0;
        const a=actual.data,b=expected.data;
        for(let i=0;i<a.length;i+=4){
          const d=Math.max(Math.abs(a[i]-b[i]),Math.abs(a[i+1]-b[i+1]),Math.abs(a[i+2]-b[i+2]),Math.abs(a[i+3]-b[i+3]));
          if(d){delta=Math.max(delta,d);pixels++;}
        }
        const f=t.fuzzy.find(([key])=>key&&[key].flat().some(x=>String(x).endsWith(url)))||t.fuzzy.find(([key])=>!key);
        const [[min,max],[lo,hi]]=f?f[1]:[[0,0],[0,0]];
        checks.push([operator,pixels===0||(delta>=min&&delta<=max&&pixels>=lo&&pixels<=hi)]);
      }
      const positive=checks.filter(([op])=>op==='==');
      row.pass=checks.length>0&&(!positive.length||positive.some(([,v])=>v))&&!checks.some(([op,v])=>op==='!='&&v);
      row.blank=row.pass&&actual.data.every(x=>x===255);
    } else row.pass=res.length>0;
  } catch(error) {
    row.error=compact(error);
    if (error.stdout) {
      try {const reason=JSON.parse(error.stdout).error;if(reason)row.error=compact(reason);}catch{}
    }
  }
  row.ms=Date.now()-time;
  return row;
}
// wptserve starts the listeners independently. An HTTP response alone can
// precede the HTTPS port by a few milliseconds on a busy host.
const ca = fs.readFileSync('suite/tools/certs/cacert.pem');
function tlsReady(port, protocol) {
  return new Promise(resolve => {
    const host = 'web-platform.test';
    const socket = tls.connect({host,port,servername:host,ca,ALPNProtocols:[protocol]});
    const finish = ok => { socket.destroy(); resolve(ok); };
    socket.once('secureConnect', () => finish(port!==9000 || socket.alpnProtocol==='h2'));
    socket.once('error', () => finish(false));
    socket.setTimeout(2000, () => finish(false));
  });
}
async function main(){
  await resume();
  if(dashboard&&!tests.length){console.log('No outstanding tests',prior.size);return;}
  output=fs.openSync(base+'.jsonl','a');
  const server=spawn('./_venv3/bin/python3',['wpt','--venv',cwd+'/suite/_venv3','--skip-venv-setup','serve','--config',cwd+'/config.json','--alias_file',cwd+'/aliases'],{cwd:'suite',env:{...process.env,PYTHONPATH:cwd+'/tlsclose'},stdio:['ignore',log,log]});
  try{
    let alive=false;
    for(let i=0;i<150;i++){
      await delay(200);
      if(server.exitCode!==null)break;
      try {
        const hook=await fetch('http://web-platform.test:8000/resources/testharnessreport.js');
        if(hook.ok&&(await hook.text()).includes('__crowserReport') &&
          await tlsReady(8443,'http/1.1') && await tlsReady(9000,'h2')){alive=true;break;}
      } catch{}
    }
    if(!alive)throw Error('wptserve or its reporter did not start');
    if(group==='reftest')({decode}=await import('./png.mjs'));
    if(engine==='chromium'){
      const certutil=fs.existsSync('nss/usr/bin/certutil')?'nss/usr/bin/certutil':'certutil';
      for(const dir of ['/tmp/.pki/nssdb','/tmp/.local/share/pki/nssdb']){
        fs.mkdirSync(dir,{recursive:true});
        execFileSync(certutil,['-N','-d','sql:'+dir,'--empty-password']);
        execFileSync(certutil,['-A','-d','sql:'+dir,'-n','WPT local CA','-t','C,,','-i','suite/tools/certs/cacert.pem']);
      }
      const {chromium}=require('./playwright-core');
      browser=await chromium.launch({executablePath:path.resolve('chrome-headless-shell-linux64/chrome-headless-shell'),args:['--disable-dev-shm-usage','--disable-popup-blocking','--autoplay-policy=no-user-gesture-required']});
      console.log('Chrome for Testing',browser.version());
    }
    console.log('Starting',engine,group,tests.length,'resume',prior.size);
    let index=0;
    async function next(){
      while(index<tests.length){
        if(server.exitCode!==null||browser&&!browser.isConnected())throw Error('control process stopped');
        const entry=tests[index++];
        const result=await test(entry);
        fs.writeSync(output,JSON.stringify(result)+'\n');
        stats.rows++;
        if(result.pass)stats.pass++;
        if(stats.rows%100===0)console.log('rows',stats.rows,'passed',stats.pass,'seconds',Math.round((Date.now()-stats.start)/1000));
      }
    }
    await Promise.all(Array.from({length:+concurrency},next));
    console.log('Complete',stats);
  } finally {
    if(browser)await deadline(3000,browser.close()).catch(()=>{});
    server.kill('SIGTERM');
  }
}
main().then(()=>process.exit(0),err=>{console.error(err);process.exit(1)});
