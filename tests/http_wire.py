"""Exercise response metadata and cancellation against a private HTTP/1.1 server."""
import gzip
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import threading
import time


MESSAGE = b"an original compressed payload " * 32
ENCODED = gzip.compress(MESSAGE, mtime=0)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path.startswith("/late"):
            time.sleep(0.45)
        if self.path == "/spell":
            self.server.fields = [(k, v) for k, v in self.headers.raw_items() if k.lower().startswith("x-wire")]
        compressed = self.path.startswith("/compressed")
        data = ENCODED if compressed else b"<!doctype html><body>done"
        self.send_response(200, "Custom status")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Content-Type", "text/plain" if compressed else "text/html")
        self.send_header("Cache-Control", "no-store")
        if compressed:
            self.send_header("Content-Encoding", "gzip")
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass  # Expected after the shortened timeout.


SCRIPT = """(async () => {
    function request(url,initial=0,change=null) {
        return new Promise(resolve => {
            const r=new XMLHttpRequest(), events=[];
            r.open("GET",url);
            r.timeout=initial;
            for(const name of ["load","error","timeout","abort"])
                r.addEventListener(name,()=>events.push(name));
            r.onloadend=e=>resolve([events,r.statusText,r.getResponseHeader("Content-Encoding"),
                r.getResponseHeader("Content-Length"),r.responseText.length,e.loaded,e.total]);
            r.send();
            if(change!==null) setTimeout(()=>{r.timeout=change},20);
        });
    }
    const spell = new XMLHttpRequest();
    spell.open("GET", "/spell", false);
    spell.setRequestHeader("x-WiRe-first", "a");
    spell.setRequestHeader("X-Wire-First", "b");
    spell.setRequestHeader("x-wire-second", "c");
    spell.send();
    const body=await request("/compressed");
    const replay=await fetch("/compressed2");
    const cutoff=await request("/late-1",5000,10);
    const cleared=await request("/late-2",180,0);
    const events=[];
    const x=new XMLHttpRequest(), y=new XMLHttpRequest();
    x.open("GET","/late-3");y.open("GET","/late-4");
    const stopped=new Promise(resolve=>{
        x.onabort=()=>events.push(["abort",x.status]);
        x.onloadend=()=>{events.push(["end",x.readyState]);resolve()};
        y.onloadend=()=>events.push("stale");
    });
    x.send();y.send();window.stop();events.push(["stop",x.readyState]);
    y.open("GET","/fresh");
    await stopped;
    return [events,body,[replay.statusText,replay.headers.get("Content-Encoding"),(await replay.text()).length],
            cutoff[0],cleared[0]];
})()"""


def main():
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as http:
        threading.Thread(target=http.serve_forever, daemon=True).start()
        try:
            url = "http://127.0.0.1:%d/" % http.server_port
            binary = str(Path(sys.argv[1]).resolve())
            result = subprocess.run([binary, "eval", url, "--json", "--script", SCRIPT,
                                     "--timeout", "12000"], timeout=25, capture_output=True, text=True)
            assert result.returncode == 0, (result.stdout[:320], result.stderr[:320])
            actual = json.loads(result.stdout)["data"]
            size = len(ENCODED)
            expected = [[["stop", 1], ["abort", 0], ["end", 4]], [["load"], "Custom status", "gzip", str(size), len(MESSAGE), size, size],
                        ["Custom status", "gzip", len(MESSAGE)], ["timeout"], ["load"]]
            assert actual == expected, (actual, expected)
            assert sorted(http.fields) == [("x-WiRe-first", "a, b"), ("x-wire-second", "c")], http.fields
            print("Header names, status text, content coding, transfer size and live XHR timeouts passed")
        finally:
            http.shutdown()


if __name__ == "__main__":
    main()
