"""Exercise opener relationship changes with two distinct loopback origins."""
import json
from pathlib import Path
import subprocess
import sys
from frame_policy import Handler, origin


class PopupHandler(Handler):
    def do_GET(self):
        path = self.path.split("?")[0]
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        kind = path.lstrip("/").split("-")[0]
        value = {
            "strict": "same-origin",
            "allow": "same-origin-allow-popups",
            "param": 'same-origin; report-to="coop"',
            "bad": "same-origin; foo=bar;",
        }.get(kind)
        if value:
            self.send_header("Cross-Origin-Opener-Policy", value)
        if kind == "repeated":
            for _ in range(2):
                self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        if path == "/lifecycle":
            body = """<!doctype html><body><iframe src="/creator"></iframe>
            <script>
            const bus=new BroadcastChannel('lifetime'),log=[];
            bus.onmessage=e=>{
                log.push(e.data);
                if(e.data==="opened"){
                    document.querySelector('iframe').remove();
                    bus.postMessage("ping");
                }
            }
            </script>"""
        elif path == "/creator":
            body = "<script>open('/independent','independent')</script>"
        elif path == "/independent":
            body = """<script>
            const bus=new BroadcastChannel('lifetime');
            bus.onmessage=e=>{
                if(e.data==="ping"){
                    bus.postMessage(opener.closed);
                    close();
                }
            };
            bus.postMessage("opened");
            </script>"""
        elif path.endswith("-main"):
            body = """<!doctype html><body>
            <form action=/neutral-form target=report>
              <input name=q value=ok>
            </form>
            <script>
              const popups=[],messages=[],reports=[];
              const bus=new BroadcastChannel('results');
              bus.onmessage=e=>reports.push(e.data);
              onmessage=e=>messages.push(e.data);
              for(const id of ["strict","allow","neutral","bad","param","other"]) {
                popups.push(open(id==="other"?"PEER/strict":"/"+id,id));
              }
              document.querySelector("form").submit();
            </script>""".replace("PEER", self.server.peer)
        else:
            body = """<!doctype html><script>
              const data=[location.pathname,!!opener,name];
              new BroadcastChannel('results').postMessage(data);
              if(opener)opener.postMessage(name,'*');
            </script>"""
        data = body.encode()
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    with origin(PopupHandler) as (server, base), origin(PopupHandler) as (_, peer):
        server.peer = peer
        binary = str(Path(sys.argv[1]).resolve())
        for mode, kept in [
            ("neutral", {"neutral", "bad", "report"}),
            ("repeated", {"neutral", "bad", "report"}),
            ("strict", {"strict", "param"}),
            ("allow", {"allow", "neutral", "bad", "report"}),
        ]:
            proc = subprocess.run([binary, "eval", base + "/" + mode + "-main",
                                   "--script", "[popups.map(p=>p.closed),reports,messages]", "--json"],
                                  text=True, capture_output=True, timeout=25, check=True)
            closed, reports, messages = json.loads(proc.stdout)["data"]
            keys = ["strict", "allow", "neutral", "bad", "param", "other"]
            assert closed == [k not in kept for k in keys], (mode, closed, reports, messages)
            assert sorted(messages) == sorted(kept), (mode, reports, messages)
            assert sorted(reports) == sorted([
                ["/" + k, k in kept, k if k in kept else ""] for k in keys[:-1]
            ] + [["/neutral-form", "report" in kept, "report" if "report" in kept else ""]]), reports
        proc = subprocess.run([binary, "eval", base + "/lifecycle", "--script", "log", "--json"],
                              text=True, capture_output=True, timeout=25, check=True)
        assert json.loads(proc.stdout)["data"] == ["opened", True], proc.stdout
        print("Opener policy, repeated fields, named forms, disconnected handles and lifetime passed")
