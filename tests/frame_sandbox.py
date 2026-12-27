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
        <iframe src="/nested"></iframe>"""
        policy = []
        if self.path != "/":
            policy = {
                "/opaque": [("Content-Security-Policy","sandbox allow-scripts")],
                "/blocked": [("Content-Security-Policy","sandbox allow-same-origin")],
                "/report": [("Content-Security-Policy-Report-Only","sandbox")],
                "/nested": [("Content-Security-Policy","sandbox allow-scripts")],
            }.get(self.path, [])
            if self.path == "/nested":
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
                "[events,Array.from(document.querySelectorAll('iframe'), f=>!!f.contentDocument)]", "--json"]
        result = subprocess.run(args, text=True, capture_output=True, timeout=25, check=True)
        events, docs = json.loads(result.stdout)["data"]
        assert sorted(events) == sorted([
            [["/leaf", True, "SecurityError"],"null"],
            [["/opaque", True, "SecurityError"],"null"],
            [["/report", False, "ok"],base]
        ]), events
        assert docs == [False, True, True, False], docs
        print("CSP sandbox, nested origin inheritance and report-only checks passed")
