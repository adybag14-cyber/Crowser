// Check that a closed keep-alive socket cannot poison the next navigation.
// Use the same private loopback namespace as the rendering tests.
import {launch, isolated} from './transport.mjs';
import {createServer} from 'node:http';
import {once} from 'node:events';
import assert from 'node:assert/strict';
import {setTimeout as delay} from 'node:timers/promises';
isolated();
const requests=[];
const server=createServer((req,res)=>{
  requests.push([req.url,req.socket.remotePort]);
  const body='<title>'+req.url.slice(1)+'</title>';
  res.writeHead(200,{'Content-Type':'text/html','Content-Length':Buffer.byteLength(body),'Cache-Control':'no-store'});
  res.end(body);
});
server.keepAliveTimeout=4000;
server.keepAliveTimeoutBuffer=0;
await once(server.listen(0,'127.0.0.1'),'listening');
const origin='http://127.0.0.1:'+server.address().port;
let browser;
try{
  browser=await launch('crowser',process.argv[2]);
  const tab=await browser.page(640,480);
  try {
    await tab.navigate(origin+'/initial');
    await tab.navigate(origin+'/second');
    assert.equal(await tab.evaluate('document.title'),'second');
    await delay(5200);
    await tab.navigate(origin+'/final');
    assert.equal(await tab.evaluate('document.title'),'final');
    assert.deepEqual(requests.map(r=>r[0]),['/initial','/second','/final']);
    assert.notEqual(requests[1][1],requests[2][1]);
  } finally {
    await tab.dispose();
  }
}finally{
  if(browser)await browser.close();
  console.log('Observed requests',requests);
  await new Promise(done=>server.close(done));
}
