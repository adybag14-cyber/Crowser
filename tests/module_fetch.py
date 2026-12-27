"""Check module graph fetch policy, error identity and import caching."""
import json
from pathlib import Path
import subprocess
import sys
from frame_policy import origin,Handler


class Modules(Handler):
    def do_GET(self):
        self.server.seen.append((self.path,self.headers.get("Origin")))
        if self.path=="/":
            body=b"<!doctype html><p>module host"
        elif self.path=="/mixed":
            self.send_response(200)
            first=sum(1 for path,_ in self.server.seen if path=="/mixed")==1
            body=b'{"value":5}' if first else b'export const value=9;'
            self.send_header("Content-Type","application/json" if first else "text/javascript")
            self.send_header("Access-Control-Allow-Origin",self.server.owner)
            self.send_header("Content-Length",str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        elif self.path=="/allowed":
            body=b"export const value=7;"
        elif self.path=="/bad":
            body=b"export const = bad;"
        elif self.path=="/graph":
            body=b"import {value} from './allowed';export default value*3;"
        elif self.path=="/denied-graph":
            body=b"import './denied';export default 42;"
        elif self.path=="/bounce":
            self.send_response(302)
            self.send_header("Location","/allowed")
            self.end_headers()
            return
        else:
            body=b"window.blockedRan=true;export default 42;"
        self.send_response(200)
        self.send_header("Content-Type","text/html" if self.path=="/" else "text/javascript")
        if self.path in {"/allowed","/graph","/bad","/denied-graph"}:
            self.send_header("Access-Control-Allow-Origin",self.server.owner)
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__=="__main__":
    binary=str(Path(sys.argv[1]).resolve())
    with origin(Modules) as (home,page), origin(Modules) as (other,remote):
        home.seen=[]
        other.seen=[]
        other.owner=page
        expr="""(async root=>{
          const out=[];
          const mod=await import(root+"/graph");
          out.push(mod.default);
          const first=await import(root+"/bad").catch(e=>e);
          const second=await import(root+"/bad").catch(e=>e);
          out.push(first.name, first===second);
          for (const name of ["/denied","/denied-graph","/bounce"]) {
            try { await import(root+name); out.push("executed") }
            catch(e) { out.push(e.name) }
          }
          out.push(Boolean(window.blockedRan));
          const json=await import(root+"/mixed",{with:{type:"json"}});
          const js=await import(root+"/mixed");
          out.push(json.default.value,js.value);
          return out;
        })("""+json.dumps(remote)+")"
        p=subprocess.run([binary,"eval",page+"/","--script",expr,"--json"],
                         text=True,capture_output=True,timeout=20)
        if p.returncode:
            raise RuntimeError([p.stdout[:500],p.stderr[:500],other.seen])
        data=json.loads(p.stdout)["data"]
        print(data,other.seen,flush=True)
        assert data==[21,"SyntaxError",True,"TypeError","TypeError","TypeError",False,5,9]
        assert other.seen.count(("/bad",page))==1 and other.seen.count(("/allowed",page))==1
        assert other.seen.count(("/mixed",page))==2
        assert other.seen.count(("/denied",page))==2
        assert all(value==page for _,value in other.seen)
