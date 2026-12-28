"""Check cross-document view transition boundaries using real loopback responses."""
from pathlib import Path
import sys

from frame_policy import Handler, origin
import json
import subprocess


class TransitionPages(Handler):
    def do_GET(self):
        path, _, mode = self.path.partition("?")
        if path == "/bounce":
            self.send_response(302)
            self.send_header("Location", (self.server.peer if mode == "foreign-hop" else "") + "/new?" + mode)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        markup = "<!doctype html>"
        if path == "/":
            markup += """<script>
                self.log=[];
                onmessage=e=>log.push(e.data);
                window.open('/old?%s');
            </script>""" % mode
        else:
            disabled = mode == ("no-old" if path == "/old" else "no-new")
            if not disabled:
                markup += "<style>@view-transition {navigation:auto;types:gallery;}body{background:green}</style>"
            if path == "/old":
                dest = "/bounce" if mode in ("foreign-hop", "local-hop") else "/new"
                if mode in ("foreign-hop", "foreign"):
                    dest = self.server.peer + dest
                markup += """<body><script>
                    onpageswap=e=>{
                        const t=e.viewTransition;
                        opener.postMessage(['swap',e.isTrusted,Boolean(t),e.activation?.navigationType??null],'*');
                        if(t&&%s){t.ready.catch(()=>{});t.skipTransition();}
                    };
                    onpagehide=()=>opener.postMessage(['hide'],'*');
                    onload=()=>requestAnimationFrame(()=>location.replace(%r));
                </script>""" % ("true" if mode == "skip" else "false", dest + "?" + mode)
            else:
                markup += """<body><script>
                    onpagereveal=e=>{
                        const t=e.viewTransition;
                        opener.postMessage(['reveal',e.isTrusted,Boolean(t),t?.types.has('gallery')??false],'*');
                        if(t){
                            t.updateCallbackDone.then(()=>opener.postMessage(['update'],'*'));
                            t.ready.then(()=>opener.postMessage(['ready'],'*'));
                            t.finished.then(()=>opener.postMessage(['finished'],'*'));
                        }
                    };
                </script>"""
        data = markup.encode()
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(TransitionPages) as (first, base), origin(TransitionPages) as (second, other):
        first.peer = other
        second.peer = base
        for mode in ("enabled", "no-old", "no-new", "skip", "foreign", "foreign-hop", "local-hop"):
            same = mode not in ("foreign", "foreign-hop")
            outgoing = same and mode != "no-old"
            incoming = outgoing and mode not in ("skip", "no-new")
            expected = [["swap", True, outgoing, "replace" if same else None], ["hide"],
                        ["reveal", True, incoming, incoming]]
            if incoming:
                expected.extend([["update"], ["ready"], ["finished"]])
            run = subprocess.run([binary, "eval", base + "/?" + mode, "--wait-function",
                                  f"log.length >= {len(expected)}", "--timeout", "6000",
                                  "--script", "log", "--json"], timeout=12, capture_output=True, text=True)
            assert run.returncode == 0, (mode, run.stdout, run.stderr)
            log = json.loads(run.stdout)["data"]
            assert log == expected, (mode, log)
    print("Page swap and reveal timing, promises, opt-outs, skip and both redirect boundaries passed")
