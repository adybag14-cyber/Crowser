"""Exercise Crowser's private Fetch cache against a real loopback origin."""
from collections import Counter
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import threading


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        self.server.seen.append((self.command,self.path,dict(self.headers)))
        self.send_response(204)
        self.end_headers()

    def do_GET(self):
        self.server.seen.append((self.command,self.path,{k.lower():v for k,v in self.headers.items()}))
        self.server.hits[self.path] += 1
        n=self.server.hits[self.path]
        validated = self.path=="/stale" and self.headers.get("If-None-Match")=='"record"'
        text=("<!doctype html><body>" if self.path=="/" else self.path+"."+str(n)).encode()
        if self.path == "/boundary":
            text = b"""<!doctype html><body><script>
              self.receipts=[];
              (async()=>{
                for(let i=0;i<4;i++){
                  // Leave a fractional network timestamp before each
                  // pair of same-origin, private-cache fetches.
                  const el=document.createElement('script');
                  el.src='/task/'+i;
                  await new Promise(resolve=>{el.onload=resolve;document.body.append(el)});
                  const read=async()=>receipts.push(await (await fetch('/expiring/'+i)).text());
                  await read();
                  await new Promise(resolve=>setTimeout(resolve,1000));
                  await read();
                }
                self.finished=true;
              })();
            </script>"""
        elif self.path.startswith("/task/"):
            text=b"/* independent network task */"
        self.send_response(304 if validated else 200)
        self.send_header("Content-Type","text/html" if self.path in ("/","/boundary") else
                         "application/javascript" if self.path.startswith("/task/") else "text/plain")
        if self.path=="/stale":
            self.send_header("ETag",'"record"')
            self.send_header("Cache-Control","max-age=60" if validated else "max-age=0")
            self.send_header("X-Version",str(n))
        elif self.path.startswith("/expiring/"):
            self.send_header("Cache-Control","max-age=1, s-maxage=120")
        elif self.path=="/no-store":
            self.send_header("Cache-Control","no-store")
        else:
            self.send_header("Cache-Control","private, max-age=120")
        if self.path=="/vary":
            self.send_header("Vary","X-Language")
        if self.path=="/cookie":
            self.send_header("Set-Cookie","session=cookie; Path=/")
        if not validated:
            self.send_header("Content-Length",str(len(text)))
        self.end_headers()
        if not validated:
            self.wfile.write(text)


script = """(async()=>{
    const get = async (path,options={})=>(await fetch(path,options)).text();
    const only={mode:"same-origin",cache:"only-if-cached"};
    const misses=async (path,opt)=>get(path,opt).then(()=>"unexpected",e=>e.name);
    const lang=key=>get("/vary",{headers:{"X-Language":key}});
    const out=[await get("/fresh"),await get("/fresh#part"),await get("/fresh",only),
      await misses("/missing",only),await get("/fresh",{cache:"no-store"}),await get("/fresh"),
      await get("/fresh",{cache:"reload"}),await get("/fresh")];
    out.push(await get("/stale"));
    const validation=await fetch("/stale");
    out.push(validation.status,validation.headers.get("X-Version"),await validation.text(),
      await get("/stale"),await lang("en"),await lang("de"),await lang("en"),
      await get("/no-store"),await get("/no-store"),
      await get("/mutate"));
    await fetch("/mutate",{method:"POST"});
    out.push(await get("/mutate"),await get("/cookie"),await get("/cookie"));
    return out;
})()"""


with ThreadingHTTPServer(("127.0.0.1",0),Handler) as server:
    server.hits=Counter()
    server.seen=[]
    threading.Thread(target=server.serve_forever,daemon=True).start()
    try:
        url="http://127.0.0.1:%d/"%server.server_port
        exe=str(Path(sys.argv[1]).resolve())
        result=subprocess.run([exe,"eval",url,"--json","--script",script,"--timeout","13000"],
                              capture_output=True,timeout=25,text=True)
        if result.returncode:
            raise RuntimeError((result.stdout[:600],result.stderr[:400]))
        data=json.loads(result.stdout)["data"]
        expected=["/fresh.1","/fresh.1","/fresh.1","TypeError","/fresh.2","/fresh.1",
                  "/fresh.3","/fresh.3","/stale.1",200,"2","/stale.1","/stale.1",
                  "/vary.1","/vary.2","/vary.1","/no-store.1","/no-store.2",
                  "/mutate.1","/mutate.2","/cookie.1","/cookie.2"]
        assert data==expected,(data,server.hits)
        assert server.hits=={"/":1,"/fresh":3,"/stale":2,"/vary":2,"/no-store":2,"/mutate":2,"/cookie":2}
        fresh=[h for m,p,h in server.seen if p=="/fresh"]
        assert fresh[-1].get("cache-control")=="no-cache" and fresh[-1].get("pragma")=="no-cache"
        result=subprocess.run([exe,"eval",url+"boundary","--json","--wait-function","self.finished===true",
                               "--script","receipts","--timeout","13000"],
                              capture_output=True,timeout=20,text=True,check=True)
        receipts=json.loads(result.stdout)["data"]
        assert receipts==[f"/expiring/{n}.{hit}" for n in range(4) for hit in (1,2)], receipts
        print("Private cache freshness, boundary timers, validators, Vary, bypass, reload, invalidation and cookie checks passed")
    finally:
        server.shutdown()
