"""Test stylesheet use and CSSOM access with local, controlled resources."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from frame_policy import Handler, origin


def evaluate(exe, url, js):
    result = subprocess.run([exe, "eval", url, "--script", js, "--json"],
                            capture_output=True, text=True, timeout=15, check=True)
    return json.loads(result.stdout)["data"]


class Sheets(Handler):
    def do_GET(self):
        headers = {}
        status = 200
        content = "p { color: green }"
        mime = "text/css"
        if self.path == "/":
            mime = "text/html"
            content = (
                '<!doctype html><link rel="stylesheet" href="/same.css">'
                f'<link rel="stylesheet" href="{self.server.other}/other.css">'
                f'<link rel="stylesheet" crossorigin href="{self.server.other}/allowed.css">'
                f'<link rel="stylesheet" href="{self.server.other}/redirect">'
                '<p>test</p>'
            )
        elif self.path == "/allowed.css":
            headers["Access-Control-Allow-Origin"] = "*"
        elif self.path == "/redirect":
            status = 302
            headers["Location"] = self.server.other + "/same.css"
        elif self.path == "/other.css":
            content = "p { background-color: rgb(1, 2, 3) }"
        data = content.encode()
        self.send_response(status)
        self.send_header("Content-Type", mime)
        for key, value in headers.items():
            self.send_header(key, value)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


SCRIPT = """(() => {
    function access(sheet) {
        if (!sheet) return 'missing';
        try { return sheet.cssRules.length; } catch (e) {
            if (e.name !== 'SecurityError') throw e;
            try { sheet.insertRule('div {}'); } catch (a) { return a.name; }
            return 'write allowed';
        }
    }
    const text = document.querySelector('p');
    const s = getComputedStyle(text);
    return [Array.from(document.querySelectorAll('link'),link=>access(link.sheet)),s.color,s.backgroundColor];
})()"""


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory() as root:
        folder = Path(root) / "page"
        folder.mkdir()
        (folder / "ok.css").write_text("p { color: green }")
        (folder.parent / "out.css").write_text("p { color: red }")
        doc = folder / "index.html"
        doc.write_text('<!doctype html><link rel="stylesheet" href="ok.css">'
                       '<link rel="stylesheet" href="../out.css"><p>test</p>')
        data = evaluate(binary, doc.as_uri(), SCRIPT)
        assert data[:2] == [["SecurityError", "missing"], "rgb(0, 128, 0)"], data
    with origin(Sheets) as (first, base), origin(Sheets) as (second, other):
        first.other = other
        second.other = base
        data = evaluate(binary, base + "/", SCRIPT)
        assert data == [[1, "SecurityError", 1, "SecurityError"],
                        "rgb(0, 128, 0)", "rgb(1, 2, 3)"], data
    print("Local folder, CSSOM reads and writes, cross-origin redirects and CORS passed")
