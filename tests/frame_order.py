"""Verify messaging and same-origin calls across two isolated loopback servers."""
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
import json
import subprocess
import sys
import time


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith("/late"):
            time.sleep(0.15)
        if self.path == "/mirror":
            data = f"""<!doctype html><body>
              <iframe id="local" src="/edit"></iframe>
              <iframe id="remote" src="{self.server.other}/edit"></iframe>
              <script>
              let seen=[],doc,original,added;
              onload=()=>{{
                doc=local.contentDocument;
                original=doc.getElementById("original");
                local.contentWindow.postMessage("add","*");
              }};
              onmessage=e=>{{
                if(e.data==="added"){{
                  added=doc.querySelector("#new");
                  seen.push(added?.textContent,original===doc.querySelector("div"),
                            original===added?.parentNode,remote.contentDocument===null);
                  local.contentWindow.postMessage("edit","*");
                }}else if(e.data==="changed"){{
                  seen.push(added===doc.getElementById("new"),added?.textContent,added?.title);
                  local.contentWindow.postMessage("remove","*");
                }}else if(e.data==="removed"){{
                  seen.push(doc.getElementById("new")===null,added?.parentNode===null,
                            doc===local.contentDocument,remote.contentDocument===null);
                  self.finished=true;
                }}
              }};
              </script>"""
        elif self.path == "/edit":
            data = """<!doctype html><div id="original"></div><script>
              let added;
              onmessage=e=>{
                if(e.data==="add"){
                  added=document.createElement('b');
                  added.id="new";added.textContent="one";
                  original.append(added);parent.postMessage("added","*");
                }else if(e.data==="edit"){
                  added.firstChild.data="two";added.title="live";parent.postMessage("changed","*");
                }else if(e.data==="remove"){
                  added.remove();parent.postMessage("removed","*");
                }
              };
              </script>"""
        elif self.path == "/":
            data = f"""<!doctype html><body>
              <script>
              const messages=[];
              window.probe=()=>77;
              onmessage=e=>messages.push([e.data.id,e.data.value,e.origin===location.origin]);
              onload=()=>{{
                for(let i=0;i<2;i++) window[i].postMessage(i+1,'*');
              }};
              </script>
              <iframe src="/late"></iframe>
              <iframe src="{self.server.other}/early"></iframe>"""
        else:
            data = """<!doctype html><script>
               onmessage=e=>{
                 let value;
                 try { value=parent.probe(); } catch { value='blocked'; }
                 parent.postMessage({id:e.data,value},'*')
               }
               </script>"""
        body=data.encode()
        self.send_response(200)
        self.send_header("Content-Type","text/html; charset=utf-8")
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


@contextmanager
def server():
    with ThreadingHTTPServer(("127.0.0.1",0),Handler) as site:
        worker=Thread(target=site.serve_forever,daemon=True)
        worker.start()
        try:
            yield site,f"http://127.0.0.1:{site.server_port}"
        finally:
            site.shutdown()
            worker.join()


if __name__=="__main__":
    exe=Path(sys.argv[1]).resolve()
    with server() as (_,other),server() as (site,base):
        site.other=other
        for attempt in range(3):
            result=subprocess.run([exe,"eval",base+"/","--wait-function","messages.length===2",
                                   "--script","messages","--json"],timeout=20,capture_output=True)
            if result.returncode:
                raise RuntimeError((result.stdout,result.stderr))
            got=json.loads(result.stdout)["data"]
            assert got==[[1,77,True],[2,"blocked",False]],(attempt,got)
        result=subprocess.run([exe,"eval",base+"/mirror","--wait-function","self.finished===true",
                               "--script","seen","--json"],timeout=20,capture_output=True)
        if result.returncode:
            raise RuntimeError((result.stdout,result.stderr))
        got=json.loads(result.stdout)["data"]
        assert got==["one",True,True,True,True,"two","live",True,True,True,True],got
    print("Frame dispatch, live document queries, identity and port-separated origin denial passed")
