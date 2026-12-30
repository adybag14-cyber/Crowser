"""Check document and network referrers on two isolated loopback origins."""
import json
from pathlib import Path
import subprocess
import sys

from frame_policy import Handler, origin


class Documents(Handler):
    def do_GET(self):
        path = self.path.split("?")[0]
        sent = self.headers.get("Referer", "")
        self.server.seen.setdefault(path, []).append(sent)
        headers = {}
        status = 200
        if path == "/popup-observation":
            from urllib.parse import parse_qs, urlsplit

            self.server.popup.append(json.loads(parse_qs(urlsplit(self.path).query)["state"][0]))
            body = "OK"
        elif path == "/docs/start":
            headers["Referrer-Policy"] = self.server.policy
            body = """<!doctype html><body>
            <script>
              const seen=[];
              window.addEventListener('message',e=>seen.push(e.data));
            </script>"""
        elif path.startswith("/to-"):
            status = 302
            headers["Location"] = self.server.peer + "/destination"
            headers["Referrer-Policy"] = path[4:]
            body = ""
        else:
            body = """<!doctype html><script>
              if(parent===window) {
                const state=JSON.stringify([document.referrer, %s,window.opener===null]);
                fetch("/popup-observation?state="+encodeURIComponent(state));
              } else {
                parent.postMessage([document.referrer, %s],"*");
              }
            </script>""" % (json.dumps(sent),json.dumps(sent))
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(data)


CLICK = """(async()=>{
  const cfg=CONFIG;
  const frame=document.createElement("iframe");
  frame.name="report";
  if (cfg.kind==="iframe") {
    if(cfg.policy) frame.referrerPolicy=cfg.policy;
    frame.src=cfg.url;
    document.body.appendChild(frame);
  } else {
    document.body.appendChild(frame);
    if (cfg.delayed) await new Promise(done=>setTimeout(done,10));
    const block=cfg.kind==="svg"?"svg":cfg.kind==="math"?"math":"span";
    const ns={html:"http://www.w3.org/1999/xhtml", svg:"http://www.w3.org/2000/svg",
              math:"http://www.w3.org/1998/Math/MathML"}[cfg.kind];
    const root=document.body.appendChild(document.createElementNS(ns,block));
    const link=root.appendChild(document.createElementNS(ns,"a"));
    link.setAttribute("href",cfg.url);
    link.setAttribute("target",frame.name);
    if(cfg.policy)link.setAttribute("referrerpolicy",cfg.policy);
    if(cfg.rel)link.setAttribute("rel",cfg.rel);
    link.dispatchEvent(new MouseEvent("click",{bubbles:true,cancelable:true}));
    link.setAttribute("referrerpolicy","unsafe-url");
  }
  for(let i=0;i<200 && !seen.length;i++)await new Promise(done=>setTimeout(done,10));
  return seen;
})()"""


def run(binary):
    with origin(Documents) as (first, home), origin(Documents) as (second, other):
        first.peer, second.peer = other, home
        full = home + "/docs/start?q=1"
        base = home + "/"
        checks = [
            ("html", home, "same-origin", "", "", False, full),
            ("html", other, "unsafe-url", "no-referrer", "", False, ""),
            ("html", home, "no-referrer", "origin", "", True, base),
            ("svg", other, "unsafe-url", "same-origin", "", False, ""),
            ("svg", other, "no-referrer", "unsafe-url", "", False, full),
            ("svg", home, "origin", "", "", True, base),
            ("math", other, "strict-origin-when-cross-origin", "", "", True, base),
            ("math", home, "unsafe-url", "", "NoReferrer", False, ""),
            ("iframe", other, "no-referrer", "", "", False, ""),
            ("iframe", other, "origin", "unsafe-url", "", False, full),
            ("html", home, "unsafe-url", "", "", False, "", "/to-no-referrer"),
            ("svg", other, "strict-origin-when-cross-origin", "", "", True, base, "/to-unsafe-url"),
        ]
        failures = []
        for i, (kind, site, default, policy, rel, delayed, expected, *redirect) in enumerate(checks):
            first.policy = default
            first.seen, second.seen = {}, {}
            first.popup, second.popup = [], []
            cfg = dict(kind=kind, url=site + (redirect or ["/destination"])[0],
                       policy=policy, rel=rel, delayed=delayed)
            script = CLICK.replace("CONFIG", json.dumps(cfg))
            result = subprocess.run([binary,"eval",full+"#fragment","--script",script,"--json"],
                                    text=True,capture_output=True,timeout=25)
            actual = json.loads(result.stdout).get("data") if result.returncode==0 else result.stderr
            network = first.seen.get("/destination",[])+second.seen.get("/destination",[])
            # noreferrer implies noopener. An ordinary target name then
            # opens a separate window, which cannot report to the parent.
            popup = first.popup + second.popup
            if rel:
                correct = actual == [] and popup == [["","",True]]
            else:
                correct = actual == [[expected,expected]] and popup == []
            if not correct or network != [expected]:
                failures.append((i,kind,actual,network,popup,expected))
        print("Matched initiator, response document and network on",len(checks)-len(failures),"of",len(checks),"navigations")
        assert not failures,failures


if __name__=="__main__":
    run(str(Path(sys.argv[1]).resolve()))
