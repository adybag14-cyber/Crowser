"""Exercise track requests, source replacement, and live WebVTT cue data."""
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
import subprocess
import sys


class Origin(BaseHTTPRequestHandler):
    def log_message(self,*args):
        pass

    def do_GET(self):
        self.server.seen.append(self.path)
        mime = "text/vtt"
        if self.path == "/":
            mime = "text/html"
            text = "<!doctype html><video></video>"
        elif self.path == "/one.vtt":
            text = """WEBVTT

NOTE Ignored

first
00:01.500 --> 00:04.500 align:end position:75% size:80%
<b>Tea &amp; coffee</b>

second
00:00:03.000 --> 00:00:05.000
More text
"""
        elif self.path == "/two.vtt":
            text = "WEBVTT\n\n00:00.000 --> 00:02.000\nReplacement\n"
        else:
            text = "not a WebVTT resource"
        payload = text.encode("utf8")
        self.send_response(200)
        self.send_header("Content-Type",mime)
        self.send_header("Content-Length",str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


def main():
    with ThreadingHTTPServer(("127.0.0.1",0), Origin) as server:
        server.seen=[]
        thread=Thread(target=server.serve_forever,daemon=True)
        thread.start()
        try:
            script="""(async()=>{
              const video=document.querySelector("video"), list=video.textTracks;
              const item=document.createElement("track");
              const added=new Promise(resolve=>list.onaddtrack=e=>resolve([e instanceof TrackEvent,e.track===item.track]));
              video.append(item);
              const track=item.track;
              track.mode="hidden";
              const read=src=>new Promise(resolve=>{
                item.onload=()=>resolve(["load",item.readyState]);
                item.onerror=()=>resolve(["error",item.readyState]);
                item.src=src;
              });
              const seen=[await added, await read("one.vtt")];
              if(item.readyState!==2)return seen;
              const list1=track.cues, first=list1.getCueById("first");
              seen.push(list1.length,first.startTime,first.endTime,first.align,first.position,
                first.size,first.getCueAsHTML().textContent);
              video.currentTime=3.5;
              seen.push(track.activeCues.length,await read("two.vtt"),list1===track.cues,
                list1.length,first.track===null,list1[0].text,await read("bad.vtt"),list1.length);
              return seen
            })()"""
            url="http://127.0.0.1:%d/"%server.server_port
            result=subprocess.run([str(Path(sys.argv[1]).resolve()),"eval",url,"--json","--timeout","12000",
                                   "--settle-ms","10000","--script",script],
                                  capture_output=True,text=True,timeout=20)
            print(result.stdout[:800],result.stderr[:400],server.seen,flush=True)
            result.check_returncode()
            data=json.loads(result.stdout)["data"]
            assert data==[[True,True],["load",2],2,1.5,4.5,"end",75,80,"Tea & coffee",2,
                          ["load",2],True,1,True,"Replacement",["error",3],0],data
            assert server.seen==["/","/one.vtt","/two.vtt","/bad.vtt"],server.seen
        finally:
            server.shutdown()
            thread.join()


if __name__=="__main__":
    main()
