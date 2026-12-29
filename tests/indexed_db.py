"""Exercise IndexedDB storage scopes with independent loopback ports and a worker."""
from http.server import BaseHTTPRequestHandler
import json
from pathlib import Path
import subprocess
import sys

from frame_policy import origin


READ = r"""
async function read() {
  try {
    const list = await indexedDB.databases();
    if (!list.length) return "empty";
    if (list.length!==1 || list[0].name!=="catalog") return "unexpected DB";
    const db = await new Promise((resolve, reject) => {
      const request=indexedDB.open("catalog");
      request.onerror=()=>reject(request.error);
      request.onsuccess=()=>resolve(request.result);
    });
    const entry = await new Promise((resolve,reject)=>{
      const request=db.transaction("books").objectStore("books").get(1);
      request.onerror=()=>reject(request.error);
      request.onsuccess=()=>resolve(request.result);
    });
    db.close();
    return [entry.name, entry.matrix.is2D, entry.matrix.e,
      entry.point instanceof DOMPointReadOnly, Object.is(entry.point.x, -0),
      entry.rect instanceof DOMRectReadOnly, entry.rect.left];
  } catch(e) {
    let name;
    try { indexedDB.open("catalog"); } catch (reason) { name=reason.name; }
    return [e.name,name];
  }
}
"""

MAIN = r"""<!doctype html><body><script>
window.report={};
const request=indexedDB.open("catalog",1);
request.onupgradeneeded=()=>{
  const store=request.result.createObjectStore("books");
  store.put({
    name:"edition",
    matrix:new DOMMatrix([1,0,0,1,9,1]),
    point:new DOMPointReadOnly(-0,0,1),
    rect:new DOMRectReadOnly(6,7,-10,11)
  },1);
};
request.onerror=()=>{window.problem=request.error.name};
request.onsuccess=()=>{
  const db=request.result;
  const frames=new Map();
  onmessage=e=>{
    for(const [frame,key] of frames){
      if(frame.contentWindow===e.source)report[key]=e.data;
    }
  };
  for (const [name,src] of [["local","/read"],["other","OTHER/read"],["sandbox","/read"]]){
    const frame=document.createElement("iframe");
    if(name==="sandbox")frame.setAttribute("sandbox","allow-scripts");
    frames.set(frame,name);
    frame.src=src;
    document.body.appendChild(frame);
  }
  const worker=new Worker("/worker.js");
  worker.onmessage=e=>{report.worker=e.data;worker.terminate()};
  worker.onerror=()=>{report.worker="worker error"};
  db.close();
};
</script>"""


DETACH = r"""(async()=>{
  const frame=document.createElement('iframe');
  await new Promise(resolve=>{frame.onload=resolve;document.body.appendChild(frame)});
  const w=frame.contentWindow;
  const complete=w.indexedDB.open("complete");
  for(let i=0;i<100 && complete.readyState!=="done";i++) {
    await new Promise(resolve=>setTimeout(resolve,5));
  }
  const before=complete.readyState;
  const other=w.IDBRequest.prototype;
  const pending=w.indexedDB.open("pending");
  frame.remove();
  const inaccessible=(request,name)=>{
    try{void request[name];return false;}
    catch(error){return error.name}
  };
  return [before,complete.readyState,pending.readyState,
          inaccessible(pending,'result'),inaccessible(complete,'error'),
          inaccessible(other,'readyState')];
})()"""


class Storage(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_GET(self):
        mime="text/html"
        if self.path == "/read":
            data="<script>"+READ+"read().then(value=>parent.postMessage(value,'*'));</script>"
        elif self.path == "/detach":
            data="<!doctype html><body>"
        elif self.path == "/worker.js":
            mime="application/javascript"
            data=READ+"read().then(value=>postMessage(value));"
        else:
            data=MAIN.replace("OTHER",self.server.peer)
        body=data.encode()
        self.send_response(200)
        self.send_header("Content-Type",mime+"; charset=utf-8")
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    with origin(Storage) as (first,url), origin(Storage) as (second,other):
        first.peer,second.peer=other,url
        result=subprocess.run([
            str(Path(sys.argv[1]).resolve()),"eval",url+"/","--json",
            "--wait-function","self.problem || Object.keys(self.report).length===4",
            "--timeout","8000","--script","self.problem || self.report",
        ],timeout=15,capture_output=True)
        if result.returncode:
            raise RuntimeError((result.stdout[:400],result.stderr[-400:]))
        actual=json.loads(result.stdout)["data"]
        row=["edition",True,9,True,True,True,-4]
        assert actual=={
            "local":row,"other":"empty","sandbox":["SecurityError","SecurityError"],"worker":row,
        },actual
        print("Frame and worker read the committed clone. Other ports and sandboxed frames were isolated.")
        output = subprocess.check_output([
            str(Path(sys.argv[1]).resolve()), "eval", url + "/detach",
            "--timeout", "8000", "--json", "--script", DETACH,
        ], timeout=15)
        status = json.loads(output)["data"]
        assert status == ["done", "done", "pending", "TypeError", "TypeError", "TypeError"], status
        print("Detached requests kept their status. Other frame properties remained inaccessible.")
