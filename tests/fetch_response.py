"""Use an acknowledged first chunk to distinguish streaming from buffering."""
from base64 import b64encode
from hashlib import sha256, sha512
from pathlib import Path
import sys
from threading import Event
import time

from frame_policy import Handler, origin
from stylesheet_origins import evaluate


JS = b"window.executions=(window.executions||0)+1"
CSS = b"p{color:green}"
TEXT = b"firstsecond"


def integrity(content, algorithm=sha256):
    return algorithm().name + "-" + b64encode(algorithm(content).digest()).decode()


class Responses(Handler):
    protocol_version = "HTTP/1.1"

    def do_POST(self):
        data = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.attempts.append((self.client_address, data))
        self.send_response(421)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        body = b""
        mime = "text/plain"
        if self.path == "/":
            mime = "text/html"
            invalid = integrity(b"other")
            body = (f'<!doctype html><script src="/code" integrity="{invalid}"></script>'
                    f'<script src="/code" integrity="{integrity(JS)}"></script>'
                    f'<link rel=stylesheet href="/color" integrity="{invalid}">'
                    '<p>unchanged</p>').encode()
        elif self.path == "/code":
            mime, body = "text/javascript", JS
        elif self.path == "/color":
            mime, body = "text/css", CSS
        elif self.path == "/ack":
            self.server.ack.set()
        elif self.path == "/case":
            self.server.field = [(k, v) for k, v in self.headers.raw_items()
                                 if k.lower() == "x-wire-mixed"]
        if self.path in ("/stream", "/invalid", "/check"):
            self.send_response(200, "Arriving")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            self.wfile.write(b"5\r\nfirst\r\n")
            self.wfile.flush()
            if self.path == "/stream":
                self.server.confirmed = self.server.ack.wait(3)
            if self.path == "/invalid":
                time.sleep(0.075)
                self.wfile.write(b"x\r\n")
                self.close_connection = True
            else:
                self.wfile.write(b"6\r\nsecond\r\n0\r\n\r\n")
            return
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    script = """(async () => {
        const res=await fetch('/stream');
        const dec=new TextDecoder(), reader=res.body.getReader();
        const first=dec.decode((await reader.read()).value);
        await fetch('/ack');
        const second=dec.decode((await reader.read()).value);
        const end=(await reader.read()).done;
        const broken=(await fetch('/invalid')).body.getReader();
        const start=dec.decode((await broken.read()).value);
        let late;
        try { await broken.read(); } catch (e) { late=e.name }
        await fetch('/case',{headers:[['X-WiRe-MiXeD','1'],['x-wire-mixed','2']]});
        const post=await fetch('/misdirected',{method:'POST',body:'sample'});
        const checks=[];
        for(const integrity of %s) {
            try { checks.push(await (await fetch('/check',{integrity})).text()) }
            catch(e) { checks.push(e.name) }
        }
        return [post.status, res.statusText, first, second, end, start, late, checks,
                window.executions, getComputedStyle(document.querySelector('p')).color];
    })()""" % repr([integrity(TEXT), integrity(TEXT, sha512).rstrip("="),
                   integrity(TEXT) + " " + integrity(b"other", sha512),
                   integrity(b"other") + " " + integrity(TEXT)])
    with origin(Responses) as (server, url):
        server.attempts = []
        server.ack = Event()
        server.confirmed = False
        data = evaluate(str(Path(sys.argv[1]).resolve()), url + "/", script)
        assert server.confirmed, data
        assert server.field == [("X-WiRe-MiXeD", "1, 2")], server.field
        assert [payload for _, payload in server.attempts] == [b"sample", b"sample"], server.attempts
        assert server.attempts[0][0] != server.attempts[1][0], server.attempts
        assert data == [421, "Arriving", "first", "second", True, "first", "TypeError",
                        ["firstsecond", "firstsecond", "TypeError", "firstsecond"],
                        1, "rgb(0, 0, 0)"], data
    print("Progressive body, late stream failure, field case and subresource integrity passed")
