"""Verify document encoding and form/frame behavior against an HTTP origin."""
import http.server
import json
import subprocess
import sys
import threading
from urllib.parse import urlsplit


class Page(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        path = urlsplit(self.path).path
        charset = "UTF-8"
        if path == "/link":
            charset = "Shift_JIS"
            doc = """<!doctype html><a href='/q?&#12354;&amp;k=&#128512;#end'>test</a>"""
        elif path == "/frames":
            charset = "windows-1252"
            doc = """<!doctype html><iframe name='dest'></iframe>
            <form action='/next' target='dest'><input name='q'></form>
            <script>
              window.results=[];
              window.addEventListener('load',()=>{
                const form=document.querySelector('form');
                const frame=document.querySelector('iframe');
                form.querySelector('input').value='a b\\u00e9\\u3042';
                form.submit();
                frame.onload=()=>{
                  window.results.push(frame.contentWindow.location.search);
                  if(window.results.length===1){
                    form.acceptCharset='Shift_JIS';
                    form.submit();
                  }
                };
              });
            </script>"""
        else:
            doc = "<p>ok</p>"
            self.server.requests.append(self.path)
        body = doc.encode("ascii")
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset="+charset)
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def evaluate(url, expression, *flags):
    p=subprocess.run([sys.argv[1],"eval",url,"--script",expression,"--json",*flags],
                     text=True,capture_output=True,timeout=15)
    if p.returncode:
        raise AssertionError((p.stdout, p.stderr))
    return json.loads(p.stdout)


with http.server.ThreadingHTTPServer(("127.0.0.1",0),Page) as httpd:
    httpd.requests=[]
    t = threading.Thread(target=httpd.serve_forever,daemon=True)
    t.start()
    try:
        origin=f"http://127.0.0.1:{httpd.server_port}"
        link=evaluate(origin+"/link",r"""(()=>{
          const a=document.querySelector("a");
          const before=a.search;
          const href=a.href;
          a.search="?\u3042#end";
          return [document.characterSet,before,href,a.search,new URL("/?\u3042",location.href).search];
        })()""")
        print(link,flush=True)
        assert link["data"]==["Shift_JIS","?%82%A0&k=%26%23128512%3B",
            origin+"/q?%82%A0&k=%26%23128512%3B#end","?%E3%81%82%23end","?%E3%81%82"]
        forms=evaluate(origin+"/frames","[location.pathname,window.results]",
                       "--wait-function","window.results?.length===2","--timeout","5000")
        print(forms,httpd.requests,flush=True)
        expected=["?q=a+b%E9%26%2312354%3B","?q=a+b%26%23233%3B%82%A0"]
        assert forms["data"]==["/frames",expected]
        assert httpd.requests==["/next"+q for q in expected]
    finally:
        httpd.shutdown()
        t.join()
