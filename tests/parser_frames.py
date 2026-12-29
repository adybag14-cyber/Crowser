"""Check that a blocked child parser yields to its parent on loopback."""
import json
from pathlib import Path
import subprocess
import sys
from threading import Event

from frame_policy import Handler, origin


class ParserHandler(Handler):
    def do_GET(self):
        kind = "text/html; charset=utf-8"
        if self.path == "/style":
            if not self.server.release.wait(timeout=3):
                self.server.stalled.set()
            kind = "text/css"
            text = "#start { color: green }"
        elif self.path == "/release":
            self.server.release.set()
            kind, text = "text/plain", "ok"
        elif self.path == "/child":
            text = """<!doctype html><head>
            <script>parent.postMessage('starting','*')</script>
            <link rel=stylesheet href=/style></head>
            <body><b id=start>before</b>
            <script id=blocked>
                document.write('<i id=written>inserted</i>');
                parent.postMessage('ran','*');
            </script>
            <u id=end>after</u>"""
        else:
            text = """<!doctype html><body>
            <script>
              const results=[];
              let first, original, frame=document.createElement('iframe');
              window.done=false;
              onmessage=e=>{
                if(e.source!==frame.contentWindow)return;
                if(e.data==='starting'){
                  first=frame.contentDocument;
                  original=first.querySelector('#start');
                  results.push(first.readyState,original?.textContent,first.querySelector('#end')===null);
                  if(location.pathname==='/adopt'){
                    // The response must remain pending while the parent's
                    // timer runs, even beyond its initial virtual slice.
                    setTimeout(()=>{
                      const other=document.implementation.createHTMLDocument('');
                      other.body.appendChild(first.querySelector('#blocked'));
                      fetch('/release');
                    },350);
                  } else {
                    fetch('/release');
                  }
                }
              };
              frame.onload=()=>{
                if(!first)return;
                const final=frame.contentDocument;
                results.push(first===final,original===final.querySelector('#start'),
                             final.querySelector('#end')?.textContent,
                             final.querySelector('#written')?.textContent || null);
                window.done=true;
              };
              frame.src='/child';
              document.body.appendChild(frame);
            </script>"""
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    with origin(ParserHandler) as (server, base):
        for route, expected in [("keep", "inserted"), ("adopt", None)]:
            server.release = Event()
            server.stalled = Event()
            p = subprocess.run(
                [str(Path(sys.argv[1]).resolve()), "eval", base + "/" + route,
                 "--wait-function", "self.done===true", "--timeout", "6500",
                 "--script", "results", "--json"],
                timeout=12, capture_output=True)
            if p.returncode:
                raise RuntimeError((p.stdout, p.stderr))
            seen = json.loads(p.stdout)["data"]
            assert not server.stalled.is_set(), (route, "blocked parent", seen)
            assert seen == ["loading", "before", True, True, True, "after", expected], (route, seen)
            print(route, seen)
