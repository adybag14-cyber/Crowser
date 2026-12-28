"""Cross-origin resource policy on ordinary and CORS-enabled subresources."""
from pathlib import Path
import sys

from frame_policy import Handler, origin
from stylesheet_origins import evaluate


class Resources(Handler):
    def do_GET(self):
        peer = self.server.peer
        policy = "Cross-Origin-Resource-Policy"
        headers = [(policy, "same-origin")]
        mime = "text/javascript"
        body = f'window.runs.push("{self.path}")'
        if self.path == "/":
            headers = []
            mime = "text/html"
            body = f"""<!doctype html><script>window.runs=[]</script>
                <script src="/local"></script>
                <script src="{peer}/blocked"></script>
                <script crossorigin src="{peer}/unapproved"></script>
                <script crossorigin src="{peer}/ok"></script>
                <script src="{peer}/site"></script>
                <script defer src="{peer}/deferred"></script>
                <script async src="{peer}/async"></script>
                <link rel=stylesheet href="{peer}/unsafe.css">
                <p>test</p>"""
        elif self.path == "/unsafe.css":
            mime = "text/css"
            body = "p { color: red }"
        elif self.path == "/ok":
            headers.append(("Access-Control-Allow-Origin", "*"))
        elif self.path == "/site":
            headers = [(policy, "same-site")]
        elif self.path == "/duplicate":
            headers *= 2
        elif self.path in ("/redirect", "/restricted-redirect"):
            self.send_response(302)
            if self.path == "/restricted-redirect":
                self.send_header(policy, "same-origin")
            self.send_header("Location", peer + "/blocked")
            self.end_headers()
            return
        payload = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", mime)
        for name, value in headers:
            self.send_header(name, value)
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(Resources) as (first, base), origin(Resources) as (second, other):
        first.peer, second.peer = other, base
        script = """(async () => {
            const peer = %r;
            async function read(url, mode = "no-cors") {
                try {
                    const res = await fetch(url, {mode});
                    return [res.type, res.status, (await res.text()).length > 0];
                } catch (e) { return e.name }
            }
            return [runs, getComputedStyle(document.querySelector("p")).color,
                    await read("/local"), await read(peer + "/ok"),
                    await read(peer + "/ok", "cors"), await read(peer + "/site"),
                    await read(peer + "/duplicate"), await read("/redirect"),
                    await read(peer + "/restricted-redirect"), await read(peer + "/redirect")];
        })()""" % other
        result = evaluate(binary, base + "/", script)
        opaque = ["opaque", 0, False]
        assert result == [["/local", "/ok", "/site"], "rgb(0, 0, 0)",
                          ["basic", 200, True], "TypeError", ["cors", 200, True],
                          opaque, opaque, "TypeError", "TypeError", opaque], result
    print("Resource policy, CORS scripts, stylesheet, redirects and opaque responses passed")
