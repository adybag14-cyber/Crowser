"""Check read permissions across actual loopback image loads and canvas copies."""
import json
import struct
import subprocess
from pathlib import Path
import sys
import zlib
from frame_policy import origin, Handler


def chunk(name, payload):
    return struct.pack(">I",len(payload)) + name + payload + struct.pack(">I",zlib.crc32(name + payload))


RED = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR",struct.pack(">IIBBBBB",1,1,8,2,0,0,0))
       + chunk(b"IDAT",zlib.compress(b"\0\xff\0\0")) + chunk(b"IEND",b""))


class Images(Handler):
    def do_GET(self):
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", self.server.other+"/red")
            self.end_headers()
            return
        body = b"<!doctype html><p>images" if self.path == "/" else RED
        self.send_response(200)
        self.send_header("Content-Type", "text/html" if self.path == "/" else "image/png")
        if self.path == "/allowed":
            self.send_header("Access-Control-Allow-Origin","*")
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)


CHECK = """async remote => {
  const make = () => document.createElement("canvas");
  const load = (src, mode) => new Promise(ok=>{
    const img = new Image();
    img.onload = () => ok(img);
    img.onerror = () => ok(null);
    if (mode) img.crossOrigin = mode;
    img.src = src;
  });
  const read = (f) => { try { f(); return "readable"; } catch(e) { return e.name } };
  const out=[];
  for (const url of [remote+"/red", "/redirect"]) {
    const image = await load(url);
    const c=make(), x=c.getContext('2d');
    x.save(); x.drawImage(image,0,0); x.restore();
    out.push(read(()=>c.toDataURL()), read(()=>c.toBlob(()=>{})),read(()=>x.getImageData(0,0,1,1)));
    const copy=make(), y=copy.getContext('2d');
    y.drawImage(c,0,0);
    out.push(read(()=>copy.toDataURL()));
    const pattern=y.createPattern(c,"repeat");
    c.width = c.width;
    out.push(read(()=>c.toDataURL()));
    x.strokeStyle=pattern;
    out.push(read(()=>c.toDataURL()));
  }
  const denied = await load(remote+"/red","anonymous");
  out.push(denied === null);
  // A different permission mode must not reuse a readable response.
  const approved = await load(remote+"/allowed","anonymous");
  const c=make(),x=c.getContext('2d');
  x.drawImage(approved,0,0);
  out.push(Array.from(x.getImageData(0,0,1,1).data));
  const opaque=await load(remote+"/allowed");
  x.drawImage(opaque,0,0);
  out.push(read(()=>c.toDataURL()));
  const fetched=await fetch(remote+"/red",{mode:"no-cors"});
  out.push(fetched.type, (await fetched.blob()).size);
  return out;
}"""


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(Images) as (home,page),origin(Images) as (_,remote):
        home.other=remote
        script="("+CHECK+")("+json.dumps(remote)+")"
        res=subprocess.run([binary,"eval",page+"/","--json","--script",script],
                           capture_output=True,text=True,timeout=18)
        if res.returncode:
            raise RuntimeError((res.stdout[:512],res.stderr[:512]))
        data=json.loads(res.stdout)["data"]
        denied="SecurityError"
        assert data == [denied,denied,denied,denied,"readable",denied]*2 + [
            True, [255,0,0,255], denied, "opaque", 0
        ],data
        print("Image redirects, CORS, opaque Fetch, canvas copies, patterns and resize passed")
