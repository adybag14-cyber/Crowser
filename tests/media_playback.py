"""Headless media playback, timeline and canvas probes with local sources."""
from pathlib import Path
from frame_policy import Handler, origin
from io import BytesIO
import json
import subprocess
import sys
import wave


def silence():
    data = BytesIO()
    with wave.open(data, "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(8000)
        out.writeframes(bytes(8000))
    return data.getvalue()


class Media(Handler):
    def do_GET(self):
        self.server.seen.append(self.path)
        kind, body = self.server.files[self.path]
        self.send_response(200)
        self.send_header("Content-Type",kind)
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


PAGE = b"""<!doctype html>
<body><audio id="a"></audio><video id="v"></video>
<script>
let done = false, result = {};
async function run() {
  const states = result.events = [];
  for (const name of ['loadstart','loadedmetadata','loadeddata','canplay','playing','seeked','pause','ended'])
    a.addEventListener(name,()=>states.push(name));
  a.src="/silence.wav";
  await a.play();
  result.duration=a.duration;
  result.loaded=[a.readyState,a.networkState,a.paused,a.buffered.end(0)];
  const end=new Promise(r=>a.onended=r);
  a.currentTime=0.25;
  await end;
  result.final=[a.currentTime,a.ended,a.paused,a.played.end(0)];
  a.src="/broken";
  try{await a.play()}catch(e){result.failed=[e.name,a.error.code]}
  result.empty=a.buffered.length;
  if (location.pathname==="/video") {
    v.src="/green";
    await v.play();
    v.pause();
    const c=document.createElement("canvas"),ctx=c.getContext("2d");
    ctx.drawImage(v,0,0);
    result.video=[v.videoWidth,v.videoHeight,v.duration,Array.from(ctx.getImageData(0,0,1,1).data)];
  }
}
run().catch(e=>result.error=String(e)).finally(()=>done=true);
</script>"""


def probe(binary,base,path):
    result=subprocess.run([binary,"eval",base+path,"--json","--timeout","10000",
                           "--wait-function","done","--script","result"],
                          capture_output=True,text=True,timeout=12)
    if result.returncode:
        raise RuntimeError((result.stdout[:600],result.stderr[:600]))
    data=json.loads(result.stdout)["data"]
    print(data,flush=True)
    assert "error" not in data and data["duration"]==0.5,data
    assert data["loaded"]==[4,1,False,0.5],data
    assert data["final"]==[0.5,True,True,0.5],data
    assert data["events"][:8]==["loadstart","loadedmetadata","loadeddata","canplay","playing",
                                "seeked","pause","ended"],data
    assert data["failed"]==["NotSupportedError",4] and data["empty"]==0,data
    if path=="/video":
        w,h,duration,pixel=data["video"]
        assert w>0 and h>0 and duration>0 and pixel[1]>100 and pixel[0]<60 and pixel[3]==255,data


def deferred(binary,base,site):
    site.files["/lazy"]=("text/html",b"""<!doctype html><body>
      <div style="height:10000px"></div>
      <audio controls id="pending" loading="lazy" src="/visible.wav"></audio>
      <audio controls hidden loading="lazy" src="/hidden.wav"></audio>
      <script>
        const order=[];
        const detached=document.createElement("audio");
        detached.loading="lazy";
        detached.src="/detached.wav";
        pending.onloadstart=()=>order.push("start");
        pending.onloadeddata=()=>{order.push("loaded");window.done=true};
        onload=()=>{order.push("window",pending.readyState);pending.scrollIntoView()};
      </script>""")
    for path in ["/visible.wav","/hidden.wav","/detached.wav"]:
        site.files[path]=("audio/wav",silence())
    site.seen.clear()
    result=subprocess.run([binary,"eval",base+"/lazy","--json","--timeout","9000",
                           "--wait-function","!!window.done","--script","order"],
                          capture_output=True,text=True,timeout=12)
    assert result.returncode==0,(result.stdout[:500],result.stderr[:500],site.seen)
    values=json.loads(result.stdout)["data"]
    assert values==["window",0,"start","loaded"],values
    assert site.seen==["/lazy","/visible.wav"],site.seen
    print("Only the deferred audio scrolled into view was fetched")


if __name__=="__main__":
    binary=str(Path(sys.argv[1]).resolve())
    with origin(Media) as (site,base):
        site.files={"/":("text/html",PAGE),"/video":("text/html",PAGE),
                    "/broken":("audio/mpeg",b"bad stream"),"/silence.wav":("audio/wav",silence())}
        site.seen=[]
        probe(binary,base,"/")
        deferred(binary,base,site)
        if len(sys.argv)>2:
            site.files["/green"]=("video/mp4",(Path(sys.argv[2])/"media/2x2-green.mp4").read_bytes())
            probe(binary,base,"/video")
