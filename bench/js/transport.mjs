// Shared local DevTools transport. Use the same protocol for each executable.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

export const hash = bytes => createHash('sha256').update(bytes).digest('hex');
export const engineFlags = ['--headless=new','--no-sandbox','--disable-gpu',
  '--disable-lcd-text','--font-render-hinting=slight','--hide-scrollbars','--disable-back-forward-cache'];
export function isolated() {
  assert.ok(process.platform === 'linux' && process.getuid() !== 0, 'Use the unprivileged Linux lab');
  assert.ok(!readFileSync('/proc/net/route','utf8').split('\n')
    .some(s => s.split(/\s+/)[1] === '00000000'), 'Use an isolated loopback namespace');
}

function endpoint(child) {
  return new Promise((resolve, reject) => {
    let log = '', found = false;
    const timer = setTimeout(() => reject(Error('DevTools startup deadline')), 20000);
    child.once('error', err => { clearTimeout(timer); reject(err); });
    child.once('exit', code => {
      clearTimeout(timer);
      reject(Error('Browser exited ' + code + ' ' + log.slice(-480)));
    });
    child.stderr.on('data', bytes => {
      if (found) return;
      log = (log+String(bytes)).slice(-16384);
      const address = log.match(/DevTools listening on (ws:\/\/[^\s]+)\r?\n/);
      if (address) {
        found = true;
        clearTimeout(timer);
        resolve(address[1]);
      }
    });
  });
}

export async function launch(name, executable) {
  isolated();
  const path = resolve(executable);
  const flags = name === 'chrome' ? engineFlags : [];
  const dir = mkdtempSync(join(tmpdir(), 'crowser-application-'));
  const child = spawn(path, [...flags,'--remote-debugging-port=0','--user-data-dir='+dir,'about:blank'],
    {stdio:['ignore','ignore','pipe']});
  let socket, sequence = 0, closed = false;
  const pending = new Map(), pages = new Map();
  function stop() {
    if (closed) return;
    closed = true;
    for (const {reject} of pending.values()) reject(Error(name+' disconnected'));
    for (const page of pages.values()) page.abort();
  }
  async function close() {
    stop();
    socket?.close();
    if (child.exitCode === null && child.signalCode === null && child.pid) {
      const done = once(child,'exit').catch(()=>{});
      child.kill();
      await Promise.race([done,delay(2000,undefined,{ref:false})]);
      if (child.exitCode === null && child.signalCode === null) {
        child.kill('SIGKILL');
        await done;
      }
    }
    rmSync(dir,{recursive:true,force:true,maxRetries:3});
  }
  function send(method, params = {}, sessionId, timeout = 15000) {
    if (closed) return Promise.reject(Error(name+' is closed'));
    const id = ++sequence;
    return new Promise((resolve,reject) => {
      const alarm = setTimeout(() => {
        pending.delete(id);
        reject(Error('Timeout on '+method));
      }, timeout);
      pending.set(id,{
        resolve(value) { clearTimeout(alarm); pending.delete(id); resolve(value); },
        reject(error) { clearTimeout(alarm); pending.delete(id); reject(error); },
      });
      socket.send(JSON.stringify({id,method,params,sessionId}));
    });
  }
  try {
    socket = new WebSocket(await endpoint(child));
    await once(socket,'open',{signal:AbortSignal.timeout(10000)});
    socket.onclose = stop;
    socket.onerror = stop;
    socket.onmessage = event => {
      const msg = JSON.parse(event.data);
      if (msg.id != null) {
        const req = pending.get(msg.id);
        if (msg.error) req?.reject(Error(msg.error.message));
        else req?.resolve(msg.result);
      } else pages.get(msg.sessionId)?.event(msg.method,msg.params);
    };
    const version = await send('Browser.getVersion');
    const identity = {product:version.product, sha256:hash(readFileSync(path)), flags};
    async function page(width = 800, height = 600) {
      const {browserContextId} = await send('Target.createBrowserContext');
      const {targetId} = await send('Target.createTarget',{url:'about:blank',browserContextId,width,height});
      const {sessionId} = await send('Target.attachToTarget',{targetId,flatten:true});
      const call = (method, params, timeout) => send(method, params, sessionId, timeout);
      const errors = [];
      let load;
      pages.set(sessionId, {
        event(method, params) {
          if (method === 'Page.loadEventFired') load?.resolve();
          if (method === 'Runtime.exceptionThrown' && errors.length<4) {
            const info = params.exceptionDetails;
            errors.push(String(info?.exception?.description || info?.text || 'Script exception').slice(0,220));
          }
        },
        abort() { load?.reject(Error(name+' target closed')); },
      });
      await call('Page.enable');
      await call('Runtime.enable');
      await call('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false});
      async function navigate(url, timeout=15000) {
        errors.length = 0;
        assert.equal(new URL(url).hostname,'127.0.0.1');
        let alarm;
        const loaded = new Promise((resolve,reject) => {
          load = {resolve,reject};
          alarm = setTimeout(() => reject(Error('Timeout waiting for load')),timeout);
        });
        try {
          const navigation = call('Page.navigate',{url},timeout).then(nav => {
            if (nav.errorText) throw Error(nav.errorText);
          });
          await Promise.all([navigation,loaded]);
        } finally {
          clearTimeout(alarm);
          load=undefined;
        }
      }
      async function evaluate(expression, awaitPromise = false, timeout = 15000) {
        const r = await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise},timeout);
        if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
        return r.result.value;
      }
      async function dispose() {
        pages.delete(sessionId);
        await send('Target.disposeBrowserContext',{browserContextId},undefined,4000);
      }
      return {call, navigate, evaluate, dispose, errors};
    }
    return {identity, page, close, pid:child.pid, alive:()=>!closed};
  } catch (e) {
    await close();
    throw e;
  }
}
