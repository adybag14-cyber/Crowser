"""Loopback checks for HTTP and HTML refresh, previous-document URLs and sandboxing."""
from pathlib import Path
import json
import subprocess
import sys
from frame_policy import origin, Handler


class RefreshHandler(Handler):
    def do_GET(self):
        self.server.paths.append(self.path)
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        if self.path == "/html-only":
            body = '<meta http-equiv=refresh content="0;/next">'
        elif self.path == "/header-only":
            self.send_header("Refresh", "0; /next")
            body = "redirecting"
        elif self.path == "/start":
            body = """<!doctype html><body><script>
              const log={};
              for(const id of ["header","element","bad","script","late","blocked"]){
                const f=document.createElement("iframe");
                const loads=log[id]=[];
                if(id==="blocked")f.sandbox="allow-same-origin";
                f.src="/"+id;
                f.onload=()=>{
                  const d=f.contentDocument;
                  if(!d)return;
                  loads.push([d.body.textContent,d.referrer]);
                  if(id==="late"&&loads.length===1){
                    d.body.innerHTML="<meta http-equiv=refresh content='.9; /next'>";
                  }
                };
                document.body.appendChild(f);
              }
            </script>"""
        elif self.path == "/header":
            self.send_header("Refresh", "0, uRl = '/next'ignored")
            body = '<meta http-equiv=refresh content="0;/unexpected">header'
        elif self.path in ("/element", "/blocked"):
            body = '<meta http-equiv=Refresh content="0...9; url=/next">' + self.path[1:]
        elif self.path == "/bad":
            body = '<meta http-equiv=refresh content="0url=/unexpected">bad'
        elif self.path == "/script":
            body = '<meta http-equiv=refresh content="0;javascript:location.href=\'/unexpected\'">script'
        else:
            body = self.path[1:]
        data = body.encode()
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    with origin(RefreshHandler) as (server, base):
        server.paths = []
        binary = str(Path(sys.argv[1]).resolve())
        proc = subprocess.run([binary, "eval", base + "/start#section", "--script", "log", "--json"],
                              text=True, capture_output=True, timeout=20, check=True)
        log = json.loads(proc.stdout)["data"]
        for key in ["header", "element", "late", "bad", "script"]:
            expected = [[key, base + "/start"]]
            if key in ("header", "element", "late"):
                expected.append(["next", base + "/" + key])
            assert log[key] == expected, (log, server.paths)
        assert server.paths.count("/next") == 3 and "/unexpected" not in server.paths, server.paths
        for source in ("/html-only", "/header-only"):
            proc = subprocess.run([binary, "text", base + source], text=True, capture_output=True,
                                  timeout=20, check=True)
            assert proc.stdout.strip() == "next", proc.stdout
        print("HTTP, meta, dynamic refresh and frame referrer checks passed")
