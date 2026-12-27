"""Check initial and nested frame policies on local servers."""
from pathlib import Path
import json
import subprocess
import sys
from frame_policy import origin, Handler

# Keep test fixtures same-origin. The browser must apply response sandbox
# restrictions even when no attribute on the frame would warn the parent.
class SandboxHandler(Handler):
    def do_GET(self):
        body = """<!doctype html><body><script>
            const events = [];
            onmessage = e => events.push([e.data,e.origin]);
        </script>
        <iframe src="/opaque"></iframe>
        <iframe src="/blocked"></iframe>
        <iframe src="/report"></iframe>
        <iframe src="/nested"></iframe>
        <script>
        const changing=document.createElement("iframe");
        changing.setAttribute("sandbox","allow-scripts allow-same-origin");
        changing.src="/blocked";
        document.body.appendChild(changing);
        changing.removeAttribute("sandbox");
        changing.src="/changed";
        </script>"""
        policy = []
        if self.path != "/":
            policy = {
                "/opaque": [("Content-Security-Policy","sandbox allow-scripts")],
                "/blocked": [("Content-Security-Policy","sandbox allow-same-origin")],
                "/report": [("Content-Security-Policy-Report-Only","sandbox")],
                "/nested": [("Content-Security-Policy","sandbox allow-scripts")],
            }.get(self.path, [])
            if self.path == "/changed":
                body = """<script>
                let message;
                try{document.domain=document.domain;message="allowed"}catch(e){message=e.name}
                parent.postMessage(["/changed",originAgentCluster,message],"*")
                </script>"""
            elif self.path == "/nested":
                body = '<iframe src="/leaf"></iframe>'
            else:
                body = """<!doctype html><script>
                let s;
                try { localStorage.getItem("ok"); s="ok" } catch(e) { s=e.name }
                top.postMessage([location.pathname,originAgentCluster,s],"*");
                </script>"""
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        for k, v in policy:
            self.send_header(k,v)
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    with origin(SandboxHandler) as (_, base):
        binary = str(Path(sys.argv[1]).resolve())
        args = [binary, "eval", base+"/", "--script",
                """(() => {
                  const docs=Array.from(document.querySelectorAll('iframe'), f=>!!f.contentDocument);
                  document.domain=document.domain;
                  return [events,docs,!!changing.contentDocument];
                })()""", "--json"]
        result = subprocess.run(args, text=True, capture_output=True, timeout=25, check=True)
        events, docs, matched = json.loads(result.stdout)["data"]
        assert sorted(events) == sorted([
            [["/leaf", True, "SecurityError"],"null"],
            [["/opaque", True, "SecurityError"],"null"],
            [["/report", False, "ok"],base],
            [["/changed", False, "allowed"],base]
        ]), events
        # The replacement opted into a domain. The parent can access the
        # new document only after opting into the matching domain too.
        assert docs == [False, True, True, False, False], docs
        assert matched, "replacement document retained the previous sandbox"
        print("CSP sandbox, nested origin inheritance and report-only checks passed")
