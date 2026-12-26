#!/usr/bin/env python3
"""Paired end-to-end browser comparison. Requires Pillow and pypdf.

Use actual binaries. No cargo run, WSL launches, browser setup for resident
workers, fixture generation, image decoding or report I/O in the timed span.
"""
import argparse
import contextlib
import datetime
import hashlib
import http.client
import http.server
import io
import json
import os
from pathlib import Path
import platform
import random
import socket
import statistics
import subprocess
import threading
import time

from PIL import Image
from pypdf import PdfReader

ENV = {k:v for k,v in os.environ.items() if k not in ("BLOOD_BROWSER_TOKEN","CROWSER_TOKEN")}
ARTICLE = ("<!doctype html><title>Plants</title><main><h1>Field guide</h1>"
           + "".join(f'<p>Plot {i} contains <strong>{i+1} trees</strong> and <a href="/plot/{i}">flowers</a>.</p>'
                     for i in range(100)) + "</main>")
PRODUCTS = "<ul>"+"".join(f'<li data-id="{i}"><a href="/tea/{i}">Tea {i}</a><b>USD {i}.50</b></li>'
                           for i in range(150))+"</ul>"
SPEC = {"rows":{"selector":"li","all":True,"fields":{"id":{"attr":"data-id","type":"number"},
        "name":"a","url":{"selector":"a","attr":"href","absolute":True},
        "price":{"selector":"b","regex":"[^0-9.]+","replace":"","type":"number"}}}}
GRID = "<table><tr><th>ID<th>Item<th>USD"+"".join(f"<tr><td>{i}<td>Tea {i}<td>{i}.50" for i in range(200))+"</table>"
JS = """<title>Inventory</title><ol></ol><script>
const list = document.querySelector("ol");
for(let i=0;i<200;i++){
  let li=document.createElement("li");li.textContent=String(i*i);list.appendChild(li)
}
</script>"""
FORM = """<label>Name<input></label><button onclick="document.querySelector('output').textContent=document.querySelector('input').value">Save</button><output></output>"""
PAINT = """<!doctype html><style>body{margin:0;background:white}
div{background:#1e6091;width:192px;height:96px}
section{background:#e9c46a;width:256px;height:128px}</style><div></div><section></section>"""
BASE = "https://example.org/a/"
JOBS = [
    ("HTML, 100 paragraphs","html",dict(html=ARTICLE)),
    ("Markdown, 100 paragraphs","markdown",dict(url=BASE,html=ARTICLE)),
    ("Text with hidden elements","text",dict(html="<style>.hidden{display:none}</style>"+"<div>Start <span class=hidden>omit</span>End</div>"*250)),
    ("Links, 150 URLs","links",dict(url=BASE,html=PRODUCTS)),
    ("Extract 150 records","extract",dict(url=BASE,html=PRODUCTS,spec=SPEC)),
    ("CSV, 200 rows","tables",dict(html=GRID,format="csv")),
    ("Metadata and JSON-LD","metadata",dict(html='<title>Catalogue</title><meta name="description" content="Tea"><script type="application/ld+json">{"name":"Tea"}</script>')),
    ("JS, create and query 200 nodes","evaluate",dict(html=JS,script="[document.querySelectorAll('li').length,document.querySelector('li:last-child').textContent]")),
    ("Type and click","text",dict(html=FORM,selector="output",actions=[{"type":"input","text":"Ada"},{"click":"button"}])),
    ("Render HTML, text and Markdown","render",dict(html="<h1>Menu</h1><p>Tea and toast</p>",outputs=["html","markdown","text"])),
    ("PNG, 640×480 colour blocks","screenshot",dict(html=PAINT,width=640,height=480)),
    ("PDF, letter, one page","pdf",dict(html=PAINT,paper="letter",print_background=True)),
]
def digest(data):
    return hashlib.sha256(data).hexdigest()


class Origin(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):
        pass

    def do_GET(self):
        body=ARTICLE.encode()
        self.send_response(200)
        self.send_header("Content-Type","text/html; charset=utf-8")
        self.send_header("Content-Length",str(len(body)))
        self.send_header("Cache-Control","no-store")
        self.end_headers()
        self.wfile.write(body)


@contextlib.contextmanager
def fixture():
    with http.server.HTTPServer(("127.0.0.1",0),Origin) as server:
        thread=threading.Thread(target=server.serve_forever,daemon=True)
        thread.start()
        try:
            yield "http://127.0.0.1:%d/article"%server.server_port
        finally:
            server.shutdown()
            thread.join()


def canonical(command,job,body):
    if not body:
        raise ValueError("empty body")
    if command=="screenshot":
        with Image.open(io.BytesIO(body)) as image:
            rgb=image.convert("RGB")
            assert image.format=="PNG" and image.size==(640,480)
            assert rgb.getpixel((5,5))==(30,96,145)
            assert rgb.getpixel((5,150))==(233,196,106)
            assert rgb.getpixel((610,450))==(255,255,255)
            return "decoded RGB",rgb.tobytes()
    if command=="pdf":
        pdf=PdfReader(io.BytesIO(body))
        dims=[(round(float(p.mediabox.width)),round(float(p.mediabox.height))) for p in pdf.pages]
        assert dims==[(612,792)] and pdf.pages[0].get_contents().get_data()
        return "page count and size only",repr(dims).encode()
    if command in ("metadata","links","extract","evaluate","render"):
        v=json.loads(body)
        if command=="evaluate":
            assert v==[200,"39601"],v
        if command=="extract":
            assert len(v["rows"])==150 and v["rows"][-1]["price"]==149.5
        if command=="links":
            assert len(v)==150
        if command=="render":
            assert v["text"]=="Menu\n\nTea and toast"
        return "parsed JSON",json.dumps(v,sort_keys=True,separators=(",",":")).encode()
    if "actions" in job:
        assert body==b"Ada",body
    if command=="tables":
        assert len(body.splitlines())==201
    if command=="text":
        assert b"omit" not in body
    return "exact bytes",body


def cli(binary,command,job):
    args=[str(binary),command]
    for k,v in job.items():
        if k=="url":
            args.append(v)
        else:
            args.append("--"+k.replace("_","-"))
            if v is not True:
                args.append(",".join(v) if k=="outputs" else v if isinstance(v,str) else json.dumps(v,separators=(",",":")))
    def invoke():
        proc=subprocess.run(args,capture_output=True,timeout=15,env=ENV)
        if proc.returncode:
            raise RuntimeError(f"{command} exited {proc.returncode}: {proc.stderr[:300]}")
        return proc.stdout
    return invoke


@contextlib.contextmanager
def resident(binary):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    cmd=[str(binary),"serve","--port",str(port),"--workers","1","--max-pages","5000","--warm-workers"]
    with subprocess.Popen(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,env=ENV) as proc:
        try:
            for _ in range(200):
                conn=http.client.HTTPConnection("127.0.0.1",port,timeout=15)
                try:
                    conn.request("GET","/ready")
                    res=conn.getresponse()
                    if res.status==200 and json.loads(res.read())["ready"]:
                        break
                except OSError:
                    pass
                conn.close()
                if proc.poll() is not None:
                    raise RuntimeError(f"service exited {proc.returncode}")
                time.sleep(0.025)
            else:
                raise RuntimeError("service readiness timeout")
            yield conn
        finally:
            conn.close()
            proc.terminate()
            try:
                proc.wait(5)
            except subprocess.TimeoutExpired:
                proc.kill()


def http_job(conn,command,job):
    data=json.dumps(job,separators=(",",":")).encode()
    def invoke():
        conn.request("POST","/v1/"+command,data,{"Content-Type":"application/json"})
        r=conn.getresponse()
        body=r.read()
        if r.status!=200:
            raise RuntimeError(f"{r.status}: {body[:300]}")
        return body
    return invoke


def summarize(pairs):
    """Resample pairs so nearby runs stay paired across both binaries."""
    median=statistics.median
    def ratio(rows):
        return median(p[0] for p in rows)/median(p[1] for p in rows)
    rng=random.Random(3201)
    spread=sorted(ratio(rng.choices(pairs,k=len(pairs))) for _ in range(2000))
    lo,hi=spread[49],spread[1949]
    return {"blood_ms":median(p[0] for p in pairs)/1e6,
            "crowser_ms":median(p[1] for p in pairs)/1e6,
            "ratio":ratio(pairs),"ci95":[lo,hi],
            "winner":"Crowser" if lo>1 else "Blood" if hi<1 else "Unclear"}


def measure(name,cmd,job,mode,calls,args):
    row={"name":name,"mode":mode,"command":cmd,"samples_ns":[]}
    reference=None
    for n in range(-args.warmup,args.runs):
        times=[0,0]
        outputs=[None,None]
        for i in ((0,1) if n%2==0 else (1,0)):
            begin=time.perf_counter_ns()
            outputs[i]=calls[i]()
            times[i]=time.perf_counter_ns()-begin
        # Validation after each pair, outside the timed region.
        for i,body in enumerate(outputs):
            check,normalized=canonical(cmd,job,body)
            if reference is None:
                reference=normalized
                row["check"]=check
                row["canonical_sha256"]=digest(normalized)
            if normalized!=reference:
                raise ValueError(f"output mismatch at pair {n}, binary {i}. {reference[:140]!r} vs {normalized[:140]!r}")
        if n>=0:
            row["samples_ns"].append(times)
    row.update(summarize(row["samples_ns"]))
    if cmd=="pdf":
        row["winner"]="Different output"
    return row


def main():
    p=argparse.ArgumentParser()
    p.add_argument("blood",type=Path)
    p.add_argument("crowser",type=Path)
    p.add_argument("--runs",type=int,default=30)
    p.add_argument("--warmup",type=int,default=4)
    p.add_argument("--output",type=Path,default=Path("bench/results.json"))
    args=p.parse_args()
    if args.runs<2 or args.warmup<1 or not __debug__:
        p.error("use at least two pairs and one warmup, with Python assertions enabled")
    binaries=[args.blood.resolve(),args.crowser.resolve()]
    results={"utc":datetime.datetime.now(datetime.timezone.utc).isoformat(),
             "platform":platform.platform(),"python":platform.python_version(),
             "cpu":next(line.split(":",1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines() if line.startswith("model name")),
             "cores":os.cpu_count(),"runs":args.runs,"warmup":args.warmup,
             "sample_order":["blood","crowser"],
             "binaries":[{"name":subprocess.check_output([str(b),"version"]).decode().strip(),
                          "sha256":digest(b.read_bytes()),"bytes":b.stat().st_size} for b in binaries],
             "jobs":[]}
    errors=[]
    with fixture() as url:
        jobs=JOBS+[("Fetch HTML over loopback","html",dict(url=url))]
        for mode in ("CLI","HTTP"):
            with contextlib.ExitStack() as stack:
                if mode=="HTTP":
                    services=[stack.enter_context(resident(b)) for b in binaries]
                for name,cmd,job in jobs:
                    calls=([cli(b,cmd,job) for b in binaries] if mode=="CLI"
                           else [http_job(c,cmd,job) for c in services])
                    try:
                        row=measure(name,cmd,job,mode,calls,args)
                        print(mode,name,round(row["blood_ms"],3),round(row["crowser_ms"],3),row["winner"],flush=True)
                    except Exception as exc:
                        row={"mode":mode,"name":name,"excluded":repr(exc)}
                        errors.append(row)
                        print("EXCLUDED",row,flush=True)
                    results["jobs"].append(row)
    args.output.parent.mkdir(exist_ok=True,parents=True)
    args.output.write_text(json.dumps(results,indent=2)+"\n",encoding="utf8")
    if errors:
        raise SystemExit("Output validation failed. Inspect the excluded jobs.")


if __name__=="__main__":
    main()
