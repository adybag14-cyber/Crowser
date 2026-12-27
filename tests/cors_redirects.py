"""Require CORS permission on each redirect, including cached redirects."""
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
import json
import subprocess
import sys


class Endpoint(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_OPTIONS(self):
        self.server.seen.append("OPTIONS "+self.path)
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin",self.server.page)
        self.send_header("Access-Control-Allow-Methods","POST, PUT")
        self.send_header("Access-Control-Allow-Headers","x-first")
        self.send_header("Access-Control-Max-Age","0" if self.path=="/fresh" else "60")
        self.end_headers()

    def do_POST(self):
        self.server.seen.append(self.command+" "+self.path)
        self.rfile.read(int(self.headers.get("Content-Length","0")))
        self.send_response(200)
        self.send_header("Access-Control-Allow-Origin",self.server.page)
        self.send_header("Content-Length","2")
        self.end_headers()
        self.wfile.write(b"ok")

    do_PUT=do_POST

    def do_GET(self):
        site = self.server
        site.seen.append(self.path)
        payload = b""
        if self.path == "/":
            self.send_response(200)
            self.send_header("Content-Type","text/html")
            payload=b"<p>local origin</p>"
        elif self.path.startswith("/complete/"):
            self.send_response(200)
            self.send_header("Access-Control-Allow-Origin",site.page)
            self.send_header("Access-Control-Allow-Credentials","true")
            payload=b"ok"
        else:
            self.send_response(302)
            self.send_header("Location","/complete"+self.path)
            self.send_header("Cache-Control","max-age=60")
            if self.path != "/blocked":
                self.send_header("Access-Control-Allow-Origin",site.page)
            if self.path == "/duplicate":
                self.send_header("Access-Control-Allow-Origin",site.page)
            if self.path != "/no-credentials":
                self.send_header("Access-Control-Allow-Credentials","true")
        self.send_header("Content-Length",str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


@contextmanager
def origin():
    with ThreadingHTTPServer(("127.0.0.1",0),Endpoint) as site:
        site.seen=[]
        thread=Thread(target=site.serve_forever,daemon=True)
        thread.start()
        try:
            yield site,"http://127.0.0.1:%d"%site.server_port
        finally:
            site.shutdown()
            thread.join()


def main():
    exe=Path(sys.argv[1]).resolve()
    with origin() as (_,page),origin() as (other,base):
        other.page=page
        script="""(async()=>{
          const root="""+json.dumps(base)+""", out=[];
          async function check(path,options={}) {
            try {
              const r=await fetch(root+path,options);
              return r.type==="opaqueredirect"?r.type:await r.text();
            } catch(error){return error.name;}
          }
          for(const path of ["/blocked","/blocked","/duplicate","/ok"]){
            out.push(await check(path));
          }
          out.push(await check("/no-credentials",{credentials:"include"}));
          out.push(await check("/approved",{credentials:"include"}));
          out.push(await check("/blocked",{redirect:"manual"}));
          out.push(await check("/allowed",{redirect:"manual"}));
          const x=new XMLHttpRequest();
          x.open("GET",root+"/blocked",false);
          try{x.send();out.push(x.status);}catch(error){out.push(error.name);}
          return out;
        })()"""
        result=subprocess.run([str(exe),"eval",page+"/","--json","--timeout","12000",
                               "--settle-ms","10000","--script",script],
                              text=True,capture_output=True,timeout=20)
        result.check_returncode()
        data=json.loads(result.stdout)["data"]
        print(data,other.seen,flush=True)
        assert data==["TypeError","TypeError","TypeError","ok","TypeError","ok",
                      "TypeError","opaqueredirect","NetworkError"],data
        destinations=[path for path in other.seen if path.startswith("/complete/")]
        assert destinations==["/complete/ok","/complete/approved"],destinations

        other.seen.clear()
        script="""(async()=>{
          const root="""+json.dumps(base)+""", out=[];
          for(const [path,header] of [["/once","x-first"],["/once","x-first"],
            ["/once","x-denied"],["/fresh","x-first"],["/fresh","x-first"]]){
            try{
              const r=await fetch(root+path,{method:"PUT",headers:{[header]:"one"}});
              out.push(await r.text());
            } catch(e){out.push(e.name)}
          }
          for (const [path, body, async] of [["/empty","",true],["/none",null,true],["/sync","payload",false]]){
            const x=new XMLHttpRequest();
            x.open("POST",root+path,async);
            x.upload.onprogress=()=>{};
            await new Promise(resolve=>{
              x.onloadend=resolve;
              x.send(body);
              if(!async)resolve();
            });
            out.push(x.responseText);
          }
          for(const early of [true,false]){
            const x=new XMLHttpRequest();
            x.open("POST",root+(early?"/early":"/late"));
            if(early)x.upload.onprogress=()=>{};
            out.push(await new Promise(resolve=>{
              x.onload=()=>resolve(x.responseText);x.onerror=()=>resolve("error");
              x.send("payload");
              if(!early)x.upload.onprogress=()=>{};
            }));
          }
          return out;
        })()"""
        result=subprocess.run([str(exe),"eval",page+"/","--json","--timeout","12000",
                               "--settle-ms","10000","--script",script],
                              text=True,capture_output=True,timeout=20,check=True)
        data=json.loads(result.stdout)["data"]
        assert data==["ok","ok","TypeError"]+["ok"]*7,data
        assert other.seen==["OPTIONS /once","PUT /once","PUT /once","OPTIONS /once",
                            "OPTIONS /fresh","PUT /fresh","OPTIONS /fresh","PUT /fresh",
                            "OPTIONS /empty","POST /empty","POST /none","POST /sync",
                            "OPTIONS /early","POST /early","POST /late"],other.seen
        print("Preflight reuse, expiry, header restrictions and upload registration passed")


if __name__=="__main__":
    main()
