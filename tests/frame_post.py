"""A pending POST to a named child must not signal an empty initial response."""
from http.server import BaseHTTPRequestHandler
import json
from pathlib import Path
import subprocess
import sys
from threading import Event

from frame_policy import origin


class FramePost(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, text, media="text/html", charset="utf-8"):
        data=text.encode()
        self.send_response(200)
        self.send_header("Content-Type",media+"; charset="+charset)
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def do_GET(self):
        if self.path=="/encoded":
            self.respond(r"""<!doctype html><body>
              <form method=post target=output accept-charset=UTF-8>
                <input name=q value="&#229;"><button type=submit>Send</button>
              </form><script>
               const dest=document.createElement('iframe');
               dest.name='output';
               document.body.append(dest);
               document.querySelector("button").formAction='/check?value=\u00e5';
               document.querySelector("button").click();
               dest.onload=()=>{window.reply=dest.contentDocument.body.textContent.trim()};
              </script>""",charset="windows-1252")
            return
        if self.path=="/replace":
            self.respond("""<!doctype html><body><script>
              window.observed=[];
              const child=document.createElement('iframe');
              child.onload=()=>{
                const text=child.contentDocument.body.textContent.trim();
                observed.push(text==="finished" ? text : "early");
                if(text==="finished")window.done=true;
              };
              onmessage=e=>{
                if(e.source===child.contentWindow && e.data==='submitted'){
                  setTimeout(()=>fetch('/unblock'),75);
                }
              };
              child.src='/submit';
              document.body.append(child);
            </script>""")
            return
        if self.path=="/submit":
            self.respond("""<!doctype html><form action="/next">
              <input type=hidden name=kind value=replacement></form>
              <script>document.querySelector('form').submit();parent.postMessage('submitted','*');</script>""")
            return
        if self.path=="/next?kind=replacement":
            if not self.server.release.wait(2):
                self.server.stalled=True
            self.respond("finished","text/plain")
            return
        if self.path=="/unblock":
            self.server.release.set()
            self.respond("ok","text/plain")
            return
        self.respond("""<!doctype html><body>
          <script>
          self.observed=[];
          window.onload=()=>{
            const frame=document.createElement('iframe');
            frame.name='reply';
            document.body.append(frame);
            const form=document.createElement('form');
            form.target='reply';
            form.method='POST';
            form.enctype='multipart/form-data';
            form.action='/post';
            const field=document.createElement('input');
            field.name='label';field.value='sample text';
            form.acceptCharset='windows-1252';
            const marker=document.createElement('input');
            marker.type='hidden';
            marker.name='_charset_';
            const legacy=document.createElement('input');
            legacy.name='café';
            legacy.value='€あ';
            form.append(field,marker,legacy);
            self.direct=new FormData(form).get('_charset_');
            form.addEventListener('formdata',e=>self.declared=e.formData.get('_charset_'));
            document.body.append(form);
            form.submit();
            frame.onload=()=>{
              observed.push(frame.contentDocument.body.textContent.trim());
              if(observed.length && observed[observed.length-1].startsWith('received'))window.done=true;
            };
            setTimeout(()=>fetch('/unblock'),50);
          };
          </script>""")

    def do_POST(self):
        self.server.payload=self.rfile.read(int(self.headers["Content-Length"]))
        if self.path.startswith("/check?"):
            self.respond(self.path,"text/plain")
            return
        if not self.server.release.wait(2):
            self.server.stalled=True
        self.respond("received &#9733; <b>literal</b> &amp;","text/plain")


if __name__=="__main__":
    with origin(FramePost) as (server,base):
        server.release=Event()
        server.payload=b""
        server.stalled=False
        run=subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",base+"/","--json",
                            "--wait-function","self.done===true","--timeout","6100","--script","[observed,direct,declared]"],
                            capture_output=True,timeout=10)
        if run.returncode:
            raise RuntimeError((run.stdout[:256],run.stderr[-256:]))
        seen,direct,declared=json.loads(run.stdout)["data"]
        assert (direct,declared)==("UTF-8","windows-1252"), (direct,declared)
        assert b'name="label"' in server.payload and b'sample text' in server.payload, server.payload
        assert b'name="caf\xe9"\r\n\r\n\x80&#12354;' in server.payload,server.payload
        assert b'name="_charset_"\r\n\r\nwindows-1252' in server.payload,server.payload
        assert not server.stalled, ("parent timer was blocked",seen)
        assert seen==["received &#9733; <b>literal</b> &amp;"],seen
        server.release.clear()
        run=subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",base+"/replace","--json",
                            "--wait-function","self.done===true","--timeout","6100","--script","observed"],
                            capture_output=True,timeout=10)
        if run.returncode:
            raise RuntimeError((run.stdout[:256],run.stderr[-256:]))
        seen=json.loads(run.stdout)["data"]
        assert not server.stalled and seen==["finished"],seen
        run=subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",base+"/encoded","--json",
                            "--wait-function","self.reply!==undefined","--timeout","6100","--script","reply"],
                           capture_output=True,timeout=10,check=True)
        assert json.loads(run.stdout)["data"]=="/check?value=%E5",run.stdout[:256]
        assert server.payload==b"q=%C3%A5",server.payload
        print("Action URL and request body follow their respective encodings")
        print("Named POST target and pre-load GET replacement each reported exactly one response")
