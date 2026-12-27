"""Exercise embedding policies, including redirects and non-immediate ancestors."""
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
from threading import Thread


class Server(ThreadingHTTPServer):
    request_queue_size = 32


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        name = self.path.strip("/")
        peer = self.server.peer
        csp = "Content-Security-Policy"
        xfo = "X-Frame-Options"
        policies = {
            "same": [(csp, "default-src 'none'; frame-ancestors 'self'; script-src 'unsafe-inline'")],
            "denied": [(csp, "frame-ancestors 'none'")],
            "duplicate": [(csp, "frame-ancestors *"), (csp, "frame-ancestors 'none'")],
            "report": [(csp + "-Report-Only", "frame-ancestors 'none'")],
            "precedence": [(csp, "frame-ancestors 'self'"), (xfo, "DENY")],
            "xfo": [(xfo, "DENY")],
            "same-xfo": [(xfo, "sameorigin")],
            "conflict": [(xfo, "sameorigin, DENY")],
            "other-xfo": [(xfo, "SAMEORIGIN")],
            "other-self": [(csp, "frame-ancestors 'self'")],
            "explicit": [(csp, "frame-ancestors " + peer)],
            "port": [(csp, "frame-ancestors http://127.0.0.1:*")],
            "nested": [(csp, "frame-ancestors 'self'")],
        }
        if name == "redirect":
            self.send_response(302)
            self.send_header("Location", "/denied")
            self.end_headers()
            return
        if not name:
            same = ["same", "denied", "duplicate", "report", "precedence", "xfo",
                    "same-xfo", "conflict", "redirect"]
            other = ["other-self", "other-xfo", "explicit", "port", "middle"]
            markup = """<!doctype html><body><script>
                window.seen=[];
                onmessage=e=>seen.push(e.data)
                </script>"""
            markup += "".join(f'<iframe src="/{path}"></iframe>' for path in same)
            markup += "".join(f'<iframe src="{peer}/{path}"></iframe>' for path in other)
        elif name == "middle":
            markup = '<!doctype html><iframe src="/nested"></iframe><script>top.postMessage("middle","*")</script>'
        else:
            markup = f'<!doctype html><script>top.postMessage({json.dumps(name)},"*")</script>'
        body = markup.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        for header, value in policies.get(name, []):
            self.send_header(header, value)
        self.end_headers()
        self.wfile.write(body)


@contextmanager
def origin(handler=Handler):
    with Server(("127.0.0.1", 0), handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server, f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    expected = sorted(["same", "same-xfo", "report", "precedence", "explicit", "port", "middle"])
    with origin() as (first, url), origin() as (second, other):
        first.peer, second.peer = other, url
        result = subprocess.run([str(Path(sys.argv[1]).resolve()), "eval", url + "/",
                                 "--script", "window.seen.slice().sort()", "--json"],
                                timeout=20, capture_output=True, check=True)
        got = json.loads(result.stdout)["data"]
        print(got)
        assert got == expected, (got, expected)
    print("Embedding policy allow, deny, redirect and ancestor checks passed")
