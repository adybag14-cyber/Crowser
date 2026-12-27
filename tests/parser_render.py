"""Exercise real parser pauses and internal resource links on a loopback origin."""
from pathlib import Path
from frame_policy import origin, Handler
import json
import subprocess
import sys
import time


class ScriptHandler(Handler):
    def do_GET(self):
        is_script = self.path.startswith("/pause")
        if is_script:
            # The preload scanner can start both requests together.
            time.sleep(0.15 if self.path == "/pause-1.js" else 0.45)
            text = "seen.push('script')"
        else:
            text = """<!doctype html><head>
            <link id="link" rel="expect" blocking="render" href="#middle">
            <script>
            let seen=[];
            requestAnimationFrame(()=>seen.push(document.getElementById('last')?'last':
                document.getElementById('middle')?'middle':'early'));
            </script></head><body>
            <script>setTimeout(()=>seen.push('timer'),0)</script>
            <script src="/pause-1.js"></script>
            <div id="middle"></div>
            <script src="/pause-2.js"></script>
            <div id="last"></div>"""
            if self.path == "/disabled":
                text = text.replace("<link ", '<link media="not all" ')
            elif self.path == "/removed":
                text = text.replace("<body>", "<body><script>link.remove()</script>")
            elif self.path == "/unknown":
                text = text.replace("#middle", "#unknown")
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/javascript" if is_script else "text/html")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    with origin(ScriptHandler) as (_, base):
        binary = str(Path(sys.argv[1]).resolve())
        for path, expected in [
            ("/", ["timer", "script", "middle", "script"]),
            ("/disabled", ["timer", "early", "script", "script"]),
            ("/removed", ["timer", "early", "script", "script"]),
            ("/unknown", ["timer", "script", "script", "last"]),
        ]:
            result = subprocess.run([binary, "eval", base + path, "--script", "seen", "--json"],
                                    capture_output=True, text=True, check=True, timeout=10)
            actual = json.loads(result.stdout)["data"]
            assert actual == expected, (path, actual)
        print("Parser waits, render targets, media and link removal passed")
