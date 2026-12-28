"""A document fetched on the CLI thread must never be requested a second time."""
from pathlib import Path
import json
import subprocess
import sys
import time

from frame_policy import Handler, origin


class Pages(Handler):
    def do_GET(self):
        self.server.visits.append(self.path)
        if self.path == "/delay":
            time.sleep(2.5)
            return
        pages = {
            "/static": "<!doctype html><title>Static</title><p>Hello</p>",
            "/repair": "<p>first<p>second",
            "/dynamic": "<title>Before</title><script>document.title='After'</script>",
            "/record": '<meta name="description" content="item"><script type="application/ld+json">{"name":"Shelf"}</script>',
            "/scripted": "<title>Initial</title><script>document.title='Updated'</script>",
        }
        body = pages[self.path].encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    exe = str(Path(sys.argv[1]).resolve())
    with origin(Pages) as (server, base):
        server.visits = []

        def read(command, path):
            result = subprocess.run([exe, command, base+path, "--json"], capture_output=True,
                                    text=True, timeout=10, check=True)
            data = json.loads(result.stdout)
            assert data["status"] == 200 and data["url"] == base+path
            return data

        assert read("html", "/static")["title"] == "Static"
        assert "<p>first</p><p>second</p>" in read("html", "/repair")["content"]
        assert "<title>After</title>" in read("html", "/dynamic")["content"]
        meta = read("metadata", "/record")["data"]
        assert meta["description"] == "item" and meta["json_ld"] == [{"name":"Shelf"}]
        assert read("metadata", "/scripted")["data"]["title"] == "Updated"
        result = subprocess.run([exe, "html", base+"/delay", "--timeout", "1100", "--json"],
                                capture_output=True, text=True, timeout=4)
        assert result.returncode == 5, (result.returncode, result.stdout, result.stderr)
        assert server.visits == ["/static", "/repair", "/dynamic", "/record", "/scripted", "/delay"]
    print("Static and scripted reads, tree repair, JSON-LD, one request per page and deadline passed")
