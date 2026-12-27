// Run from a directory with ws installed. No external network access.
import { createSecureServer } from 'node:http2';
import { createRequire } from 'node:module';
import { resolve, join } from 'node:path';
import { tmpdir } from 'node:os';
import { mkdtempSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { execFile, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { promisify } from 'node:util';
import assert from 'node:assert/strict';

const { WebSocketServer, Receiver, Sender } = createRequire(resolve('package.json'))('ws');
const exe = resolve(process.argv[2]);
const folder = mkdtempSync(join(tmpdir(), 'crowser-ws-'));
const ssl = (...args) => execFileSync('openssl', args, { cwd: folder, stdio: 'ignore' });
const read = name => readFileSync(join(folder, name));
const run = promisify(execFile);

async function exercise(enabled) {
  const requests = [];
  const server = createSecureServer({
    key: read('leaf.key'), cert: read('leaf.pem'), allowHTTP1: true,
    settings: { enableConnectProtocol: enabled },
  });
  const h1 = new WebSocketServer({ noServer: true, perMessageDeflate: false });
  server.on('upgrade', (req, socket, head) => {
    requests.push(['h1', req.url]);
    assert.equal(req.headers.authorization, 'Basic ' + Buffer.from('test+local:with:punctuation').toString('base64'));
    assert.equal(req.headers.host, '127.0.0.1:' + server.address().port);
    h1.handleUpgrade(req, socket, head, ws => {
      ws.on('message', (data, binary) => ws.send(data, { binary }));
    });
  });
  server.on('stream', (stream, headers) => {
    requests.push(['h2', headers[':path']]);
    assert.equal(headers[':method'], 'CONNECT');
    assert.equal(headers.authorization, 'Basic ' + Buffer.from('test+local:with:punctuation').toString('base64'));
    assert.equal(headers[':protocol'], 'websocket');
    assert.equal(headers[':scheme'], 'https');
    assert.equal(headers[':authority'], '127.0.0.1:' + server.address().port);
    assert.equal(headers.origin, 'https://' + headers[':authority']);
    assert.equal(headers['sec-websocket-version'], '13');
    assert.equal(headers['sec-websocket-protocol'], 'chat');
    for (const name of ['connection', 'upgrade', 'sec-websocket-key']) {
      assert.equal(headers[name], undefined);
    }
    if (headers[':path'] === '/deny') {
      stream.respond({ ':status': 403 });
      stream.end();
      return;
    }
    stream.respond({ ':status': 200, 'sec-websocket-protocol': 'chat', 'set-cookie': 'echo=ready; Secure; Path=/' });
    const receiver = new Receiver({ isServer: true });
    const sender = new Sender(stream);
    receiver.on('message', (data, binary) => {
      sender.send(data, { binary, fin: true, mask: false }, err => assert.ifError(err));
    });
    receiver.on('conclude', (code, reason) => sender.close(code, reason, false, () => stream.end()));
    stream.on('data', data => receiver.write(data));
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  try {
    const origin = 'https://127.0.0.1:' + server.address().port;
    const trial = async (path, trust) => {
      const script = 'new Promise(resolve=>{' +
        'const ws=new WebSocket(' + JSON.stringify(origin.replace('https://', 'wss://test%2Blocal:with%3Apunctuation@') + path) + ',"chat");' +
        'ws.binaryType="arraybuffer";const out=[];' +
        'ws.onopen=()=>{out.push(ws.protocol,document.cookie);ws.send("echo λ")};' +
        'ws.onmessage=e=>{if(typeof e.data==="string"){out.push(e.data);ws.send(new Uint8Array([5,7,9]))}' +
        'else{out.push(Array.from(new Uint8Array(e.data)));ws.close(1000,"done")}};' +
        'ws.onerror=()=>resolve("denied");ws.onclose=e=>resolve(out.concat(e.code,e.reason))})';
      const env = { ...process.env };
      if (trust) env.CROWSER_EXTRA_CA_CERTS = join(folder, 'ca.pem');
      else delete env.CROWSER_EXTRA_CA_CERTS;
      const { stdout } = await run(exe, ['eval', origin, '--html', '<body>', '--script', script, '--json',
        '--timeout', '8000'], { env, timeout: 15000 });
      return JSON.parse(stdout).data;
    };
    assert.equal(await trial('/untrusted', false), 'denied');
    assert.deepEqual(await trial('/echo?v=1', true), ['chat', enabled ? 'echo=ready' : '', 'echo λ', [5, 7, 9], 1000, 'done']);
    if (enabled) assert.equal(await trial('/deny', true), 'denied');
    assert.deepEqual(requests, enabled ?
      [['h2', '/echo?v=1'], ['h2', '/deny']] : [['h1', '/echo?v=1']]);
    console.log(enabled ? 'Extended CONNECT' : 'HTTP/1.1 fallback', requests);
  } finally {
    server.close();
    h1.close();
  }
}

try {
  ssl('req', '-x509', '-nodes', '-newkey', 'rsa:2048', '-keyout', 'ca.key',
      '-out', 'ca.pem', '-days', '1', '-subj', '/CN=Crowser loopback test CA');
  ssl('req', '-new', '-nodes', '-newkey', 'rsa:2048', '-keyout', 'leaf.key',
      '-out', 'leaf.csr', '-subj', '/CN=127.0.0.1');
  writeFileSync(join(folder, 'extensions'), 'subjectAltName=IP:127.0.0.1\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n');
  ssl('x509', '-req', '-in', 'leaf.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key', '-CAcreateserial',
      '-out', 'leaf.pem', '-days', '1', '-extfile', 'extensions');
  await exercise(true);
  await exercise(false);
} finally {
  rmSync(folder, { recursive: true, force: true });
}
