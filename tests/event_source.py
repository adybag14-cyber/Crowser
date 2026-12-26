"""Exercise EventSource over HTTP, including reconnection, syntax, and cancellation."""
import http.server
import json
from pathlib import Path
import subprocess
import sys
import threading


class Origin(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        mime = "text/event-stream; charset=utf-8"
        if self.path == "/":
            body, mime = "<p>ready</p>", "text/html"
        elif self.path == "/wrong":
            body, mime = "data: must not dispatch\n\n", "text/plain"
        elif self.path == "/feed":
            event_id = self.headers.get("Last-Event-ID")
            if event_id:
                event_id = event_id.encode("latin1").decode("utf-8")
            self.server.requests.append((self.headers.get("Accept"), event_id, self.headers.get("Cache-Control")))
            if event_id is None:
                body = ("\ufeff:comment\r\nretry: 20\rid: café…\r\n"
                        "event: update\ndata: café\r\ndata:  second\n\n"
                        "id: unfinished\ndata: incomplete")
            else:
                body = "id: broken\0value\rdata: done\r\rdata: late\n\n"
        else:
            self.send_error(404)
            return
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Origin) as server:
    server.requests = []
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        base = "http://127.0.0.1:%d" % server.server_port
        script = """(async()=>{
          const results=[];
          try {new EventSource("http://bad host/");} catch(e){results.push(e.name);}
          await new Promise(resolve=>{
            const source=new EventSource("feed",{withCredentials:true});
            results.push(source.readyState,source.withCredentials,source.url);
            source.onopen=function(){results.push(this.readyState);};
            source.addEventListener("update",e=>results.push([e.data,e.origin,e.lastEventId]));
            source.onerror=()=>results.push(source.readyState);
            source.onmessage=e=>{
              results.push([e.data,e.lastEventId]);
              source.close();source.close();
              results.push(source.readyState);
              resolve();
            };
          });
          await new Promise(resolve=>{
            const wrong=new EventSource("/wrong");
            wrong.onerror=()=>{results.push(wrong.readyState);resolve();};
          });
          return results;
        })()"""
        r = subprocess.run([str(Path(sys.argv[1]).resolve()), "eval", base + "/", "--json",
                            "--timeout", "6000", "--script", script],
                           capture_output=True, text=True, timeout=10)
        print(r.stdout[:800], r.stderr[:300], server.requests[:8])
        r.check_returncode()
        assert json.loads(r.stdout)["data"] == [
            "SyntaxError", 0, True, base + "/feed", 1, ["café\n second", base, "café…"],
            0, 1, ["done", "café…"], 2, 2
        ]
        assert server.requests == [("text/event-stream", None, "no-cache"), ("text/event-stream", "café…", "no-cache")]
    finally:
        server.shutdown()
        thread.join()
