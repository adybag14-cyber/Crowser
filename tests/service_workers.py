"""Real script, lifecycle, messaging and fetch interception on loopback."""
import http.server
import json
from pathlib import Path
import subprocess
import sys
import threading

PROGRAM = """
self.addEventListener("install", event => {
  event.waitUntil(Promise.resolve().then(()=>{ self.installed=true; }));
});
self.addEventListener("activate",event=>event.waitUntil(self.clients.claim()));
self.addEventListener("message",event=>{
  event.source.postMessage([event.data, self.installed, self instanceof ServiceWorkerGlobalScope]);
});
self.addEventListener("fetch",event=>{
  if(new URL(event.request.url).pathname==="/app/handled")
    event.respondWith(new Response("handled here",{headers:{"Content-Type":"text/plain"}}));
});
"""

class Origin(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.urls.append(self.path)
        mime="text/plain"
        if self.path=="/app/sw.js":
            text,mime=PROGRAM,"text/javascript"
        elif self.path=="/app/":
            text,mime="<p>client</p>","text/html"
        elif self.path=="/app/bad.js":
            text="Not JavaScript"
        else:
            text="from origin"
        data=text.encode()
        self.send_response(200)
        self.send_header("Content-Type",mime)
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with http.server.ThreadingHTTPServer(("127.0.0.1",0),Origin) as server:
    server.urls=[]
    thread=threading.Thread(target=server.serve_forever,daemon=True)
    thread.start()
    try:
        url="http://127.0.0.1:%d/app/"%server.server_port
        script="""(async()=>{
          const sw=navigator.serviceWorker;
          const reg=await sw.register("sw.js");
          const received=new Promise(ok=>{sw.onmessage=e=>ok([e.data,e.source===reg.active]);});
          const active=await sw.ready;
          reg.active.postMessage("hello");
          const reply=await received;
          const content=await (await fetch("handled")).text();
          const fallback=await (await fetch("network")).text();
          const result=[reg===active,reg.active.state,sw.controller===reg.active,reply,content,fallback];
          result.push(await reg.unregister(),(await sw.getRegistrations()).length);
          for(const [script,scope] of [["bad.js","./"],["sw.js","/"],["https://outside.test/sw.js","./"]]){
            try {await sw.register(script,{scope});result.push("accepted");}
            catch(e){result.push(e.name);}
          }
          return result;
        })()"""
        result=subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",url,"--json",
                                "--timeout","10000","--script",script],
                              text=True,capture_output=True,timeout=15)
        print(result.stdout[:1200],result.stderr[:800],server.urls,flush=True)
        result.check_returncode()
        data=json.loads(result.stdout)["data"]
        assert data==[True,"activated",True,[["hello",True,True],True],"handled here","from origin",
                      True,0,"TypeError","SecurityError","SecurityError"],data
        assert "/app/handled" not in server.urls and "/app/network" in server.urls
    finally:
        server.shutdown()
        thread.join()
