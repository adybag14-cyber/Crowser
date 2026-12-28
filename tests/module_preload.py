"""Observe module preload requests at a pair of loopback origins."""
import sys
from pathlib import Path

from frame_policy import Handler, origin
from stylesheet_origins import evaluate


class Modules(Handler):
    def do_GET(self):
        self.server.requests.append((self.path, self.headers.get("Referer")))
        headers = {}
        mime = "text/javascript"
        if self.path == "/doc":
            mime = "text/html"
            code = """<!doctype html><meta name=referrer content=no-referrer>
            <base href="/base/"><script>self.runs=[]</script>
            <script type=module>import './child';runs.push('inline')</script>
            <script type=module referrerpolicy="origin">import './from-base'</script>"""
        elif self.path == "/bad":
            mime = "text/plain"
            code = 'throw Error("should not execute")'
        else:
            if self.path == "/allowed":
                headers["Access-Control-Allow-Origin"] = "*"
            code = f'runs.push("{self.path}"); export const count=runs.length;'
        content = code.encode()
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(content)))
        for key, value in headers.items():
            self.send_header(key, value)
        self.end_headers()
        self.wfile.write(content)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(Modules) as (first, base), origin(Modules) as (second, other):
        first.requests, second.requests = [], []
        result = evaluate(binary, base + "/doc", """(async()=>{
            const remote=%r;
            function preload(path,policy){
                return new Promise(resolve=>{
                    const l=document.createElement('link');
                    l.rel='modulepreload';l.href=path;
                    if(policy)l.referrerPolicy=policy;
                    l.onload=()=>resolve('load');l.onerror=()=>resolve('error');
                    document.head.append(l);
                })
            }
            const outcomes=await Promise.all([preload('/once','origin'), preload('/bad'),
                preload(remote+'/deny'),preload(remote+'/allowed','no-referrer')]);
            const early=runs.slice();
            const a=await import('/once'),b=await import('/once');
            await import(remote+'/allowed');
            return [outcomes,early,a===b,runs];
        })()""" % other)
        assert result == [["load", "error", "error", "load"],
                          ["/base/child", "inline", "/base/from-base"], True,
                          ["/base/child", "inline", "/base/from-base", "/once", "/allowed"]], result
        assert [v for name, v in first.requests if name == "/once"] == [base + "/"], first.requests
        assert ("/base/child", None) in first.requests, first.requests
        assert ("/base/from-base", base + "/") in first.requests, first.requests
        assert [v for name, v in second.requests if name == "/allowed"] == [None], second.requests
    print("Module preloads preserve referrer policy, origin checks and execution timing")
