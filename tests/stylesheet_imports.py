"""Exercise author stylesheet dependencies and parser scheduling on loopback."""
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import urlsplit

from frame_policy import Handler, origin


class Sheets(Handler):
    def do_GET(self):
        path = urlsplit(self.path).path
        self.server.requests.append(path)
        headers = {}
        status = 200
        mime = "text/css"
        common = """<p id="sample">text</p>
        <script>
          function read() {
            const style = getComputedStyle(document.querySelector('p'));
            return [style.position, style.marginTop, style.paddingLeft, style.color];
          }
          self.parsed = read();
        </script>"""
        if path in ("/", "/inline", "/failure", "/policy"):
            mime = "text/html"
            preamble = '<script>self.events=[]</script>'
            if path == "/inline":
                content = '<style>@import "/entry" screen;' \
                          'p { color: rgb(3, 4, 5) }</style>'
            else:
                if path == "/policy":
                    headers["Content-Security-Policy"] = "style-src 'self'"
                href = {"/failure": "/failure.css", "/policy": "/policy.css"}.get(path, "/entry")
                content = '<link rel="stylesheet" href="' + href + '" ' \
                          'onload="events.push(1)" onerror="events.push(0)">'
            content = "<!doctype html>" + preamble + content + common
        elif path == "/remote":
            mime = "text/html"
            content = '<!doctype html><style>@import "' + self.server.other + '/remote.css";</style>' + common
        elif path == "/remote.css":
            content = "p{position:fixed;color:rgb(55, 33, 11)}"
        elif path == "/pending":
            mime = "text/html"
            content = """<!doctype html><body><script>
              const styles = ["/remote.css",REMOTE].map(url=>{
                const style=document.createElement('style');
                style.textContent='@import url("'+url+'");';
                document.head.appendChild(style);
                const rule=style.sheet.cssRules[0];
                const media=rule.media;
                return {rule, media, pending: rule.styleSheet===null};
              });
              self.readImports=()=>styles.map(({rule,media,pending})=>{
                let result;
                try{result=rule.styleSheet.cssRules.length}catch(e){result=e.name}
                return [pending,media===rule.media,result];
              });
            </script>""".replace("REMOTE",json.dumps(self.server.other+"/remote.css"))
        elif path == "/dynamic":
            mime = "text/html"
            content = """<!doctype html><p>live</p><script>
              self.events=[];
              const style=document.createElement("style");
              style.onload=()=>events.push(getComputedStyle(document.querySelector("p")).position);
              style.onerror=()=>events.push("error");
              document.head.append(style);
              style.textContent='@import "/not-requested.css";';
              style.firstChild.data='@import "/dynamic.css";';
              const stale=document.createElement("style");
              stale.textContent='@import "/too-late.css";';
              document.head.append(stale);
              stale.remove();
              function read(){return getComputedStyle(document.querySelector("p")).position}
              self.parsed=read();
            </script>"""
        elif path == "/dynamic.css":
            content = '@import "data:text/css,p%7Bposition%3Afixed%7D";'
        elif path == "/entry":
            status = 302
            headers["Location"] = "/sheets/parent.css"
            content = ""
        elif path == "/sheets/parent.css":
            content = """
            /* @import "/not-requested.css"; */
            @import url("nested/child.css");
            @import "print.css" print;
            @import "last.css" layer(theme) supports(display:block) screen;
            @import "never.css" supports(no-such-property: none);
            p { margin-top: 5px }
            @import "/too-late.css";"""
        elif path == "/sheets/nested/child.css":
            content = '@import "../base.css"; p {margin-top:12px; padding-left:7px}'
        elif path == "/sheets/base.css":
            content = '@import "parent.css#cycle"; p {position:fixed; padding-left:30px}'
        elif path == "/sheets/last.css":
            content = "p {color: rgb(9, 8, 7)}"
        elif path == "/sheets/print.css":
            content = "p {position:relative}"
        elif path == "/failure.css":
            content = '@import "bad.css";p {position:absolute}'
        elif path == "/bad.css":
            mime = "text/plain"
            headers["X-Content-Type-Options"] = "nosniff"
            content = "p {padding-left:40px}"
        elif path == "/policy.css":
            content = '@import "' + self.server.other + '/outside.css"; p{position:relative}'
        else:
            content = "p { color: red !important; position: absolute !important }"
        body = content.encode()
        self.send_response(status)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)


def run(exe, url):
    process = subprocess.run([exe, "eval", url, "--script", "[parsed,read(),events]",
                              "--json"], capture_output=True, timeout=20)
    if process.returncode:
        raise RuntimeError((url, process.stdout[:256], process.stderr[-480:]))
    return json.loads(process.stdout)["data"]


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(Sheets) as (first, url), origin(Sheets) as (other, origin2):
        first.requests, other.requests = [], []
        first.other = origin2
        for path, color, events in [("/", "rgb(9, 8, 7)", [1]), ("/inline", "rgb(3, 4, 5)", [])]:
            first.requests.clear()
            actual = run(binary, url + path)
            expected = ["fixed", "5px", "7px", color]
            assert actual == [expected, expected, events], (actual, first.requests)
            assert first.requests.count("/sheets/parent.css") == 1, first.requests
            assert not set(first.requests).intersection(
                ["/too-late.css", "/not-requested.css", "/sheets/never.css"]), first.requests
        early, late, events = run(binary, url + "/failure")
        assert early == late and early[0] == "absolute" and early[2] == "0px" and events == [0], (
            early, late, events)
        early, late, events = run(binary, url + "/policy")
        assert early == late and early[0] == "relative" and not other.requests, (early, late, other.requests)
        first.requests.clear()
        early, late, events = run(binary, url + "/dynamic")
        assert (early, late, events) == ("static", "fixed", ["fixed"]), (early, late, events, first.requests)
        assert not set(first.requests).intersection(["/not-requested.css", "/too-late.css"]), first.requests
        pending = subprocess.check_output([binary,"eval",url+"/pending","--script","readImports()","--json"],timeout=20)
        assert json.loads(pending)["data"] == [[True, True, 1], [True, True, "SecurityError"]], pending
        js = """(() => {
             const main=document.styleSheets[0], child=main.cssRules[0].styleSheet;
             let result;
             try {result=child.cssRules.length;} catch (e) {result=e.name;}
             return [child.parentStyleSheet===main, result, parsed, read()];
           })()"""
        raw = subprocess.check_output([binary,"eval",url+"/remote","--script",js,"--json"],timeout=20)
        same, status, before, after = json.loads(raw)["data"]
        assert same and status == "SecurityError" and before == after and after[3] == "rgb(55, 33, 11)", (
            same, status, before, after)
        print("Nested and dynamic styles, script blocking, redirects, conditions, cycles and policy passed.")
