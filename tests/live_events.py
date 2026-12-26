"""Prove that server-sent events arrive before EOF, including split UTF-8."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import threading
import time


class Feed(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.paths.append(self.path)
        streaming = self.path in ("/live","/events","/cors")
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream" if streaming else "text/html")
        if self.path == "/cors":
            self.send_header("Access-Control-Allow-Origin","*")
        self.end_headers()
        if self.path in ("/events", "/cors"):
            self.wfile.write(b"data: cross-origin\n\n")
        elif self.path == "/ack":
            self.server.ack.set()
            self.wfile.write(b"ok")
        elif streaming:
            self.wfile.write(b"data: one\r\n\r\n")
            self.wfile.flush()
            # A client that waits for EOF cannot acknowledge this event.
            if not self.server.ack.wait(timeout=3):
                return
            self.server.delivered = True
            self.wfile.write(b"id: next\rdata: caf\xc3")
            self.wfile.flush()
            time.sleep(0.05)
            self.wfile.write(b"\xa9\r\r")
            self.wfile.flush()
            # Keep the connection open until canceled by the reader.
            self.server.finished.wait(timeout=6)
        else:
            self.wfile.write(b"<p>event client</p>")


def exercise(binary):
    with ThreadingHTTPServer(("127.0.0.1", 0), Feed) as origin:
        origin.paths = []
        origin.ack = threading.Event()
        origin.finished = threading.Event()
        origin.delivered = False
        thread = threading.Thread(target=origin.serve_forever, daemon=True)
        thread.start()
        base = "http://127.0.0.1:%d" % origin.server_port
        js = """new Promise((resolve, reject) => {
          const feed = new EventSource('/live'), seen = [];
          feed.onerror = () => { feed.close(); reject(new Error("stream error")); };
          feed.onmessage = event => {
            seen.push([event.data,event.lastEventId]);
            if (event.data === "one") fetch("/ack").catch(reject);
            if (seen.length === 2) { feed.close();resolve(seen); }
          };
        })"""
        try:
            result = subprocess.run([str(binary), "eval", base, "--script", js, "--json",
                                     "--timeout", "8000", "--settle-ms", "5000"],
                                    capture_output=True, text=True, timeout=11)
            print(result.stdout[:450], result.stderr[:300], origin.paths)
            result.check_returncode()
            assert origin.delivered, "client did not acknowledge before EOF"
            assert json.loads(result.stdout)["data"] == [["one", ""], ["café", "next"]]
            assert origin.paths == ["/", "/live", "/ack"]
            with ThreadingHTTPServer(("127.0.0.1", 0), Feed) as other:
                other.paths = []
                server = threading.Thread(target=other.serve_forever, daemon=True)
                server.start()
                try:
                    secondary = "http://127.0.0.1:%d" % other.server_port
                    js = """(async()=>{
                      const read = (url, auth) => new Promise(resolve=>{
                        const feed=new EventSource(url,{withCredentials:auth});
                        feed.onmessage = e=>{feed.close();resolve(e.data);};
                        feed.onerror = ()=>{feed.close();resolve("rejected");};
                      });
                      const origin = %s;
                      return [await read(origin+"/events",false), await read(origin+"/cors",true),
                              await read(origin+"/cors",false)];
                    })()""" % json.dumps(secondary)
                    check = subprocess.run([str(binary),"eval",base,"--script",js,"--json",
                                            "--timeout","8000","--settle-ms","5000"],
                                           capture_output=True,text=True,timeout=11)
                    print(check.stdout[:420],check.stderr[:180])
                    check.check_returncode()
                    assert json.loads(check.stdout)["data"]==["rejected","rejected","cross-origin"]
                finally:
                    other.shutdown()
                    server.join()
        finally:
            origin.finished.set()
            origin.shutdown()
            thread.join()


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve())
