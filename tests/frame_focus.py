"""Real parent and child documents with and without a live autofocus target."""
import json
from pathlib import Path
import subprocess
import sys
from frame_policy import Handler, origin


class FocusFrames(Handler):
    def do_GET(self):
        remove = self.path == "/detach"
        script = "frameElement.remove();" if remove else ""
        text = """<!doctype html><body>
          <script>
          window.result=[];
          onmessage=e=>result.push(e.data);
          </script>
          <iframe id=child srcdoc="<input autofocus><script>
           parent.postMessage(frameElement?.id || 'absent','*');
           %s
          </script>"></iframe>
          <script>window.onload=()=>setTimeout(()=>requestAnimationFrame(()=>{
            result.push(document.getElementById('child')!==null,document.activeElement.localName);
            window.done=true;
          }),500);</script>""" % script
        data = text.encode()
        self.send_response(200)
        self.send_header("Content-Type","text/html; charset=utf-8")
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__=="__main__":
    with origin(FocusFrames) as (server,base):
        for route,expected in [("/stay",["child",True,"iframe"]),("/detach",["child",False,"body"])]:
            p = subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",base+route,"--json",
                                "--wait-function","self.done===true","--script","result","--timeout","5000"],
                               capture_output=True,timeout=10)
            if p.returncode:
                raise RuntimeError(p.stdout[:320])
            result=json.loads(p.stdout)["data"]
            print(route,result)
            assert result==expected,(result,expected)
