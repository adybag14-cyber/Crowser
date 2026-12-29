"""Compare native PDF output against each browser's own WPT print references."""
import base64
from concurrent.futures import ProcessPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from urllib.parse import urljoin, urlparse
from urllib.request import urlopen

from PIL import ImageChops
import pypdfium2 as pdfium

ROOT = Path.cwd()
WAIT = """!document.documentElement||(
  window.__printStarted||(window.__printStarted=1,
   document.documentElement.dispatchEvent(new Event("TestRendered",{bubbles:true}))),
  !/(^| )reftest-wait( |$)/.test(document.documentElement.className))"""


def selected(ranges, count):
    if not ranges:
        return list(range(count))
    included = set()
    for item in ranges:
        start, end = (item[0],item[0]) if len(item)==1 else item
        start = 1 if start is None else start
        end = count if end is None else end
        included.update(range(start - 1, min(end,count)))
    return sorted(included)


def render(engine, url, test):
    timeout = 63 if test["long"] else 13
    args = ["/usr/bin/prlimit", "--as=1073741824", str(ROOT/engine), "pdf", url, "--json",
            "--paper", "5in 3in", "--margin", "0.5in", "--print-background",
            "--viewport", "800x600", "--timeout", str(timeout * 1000)]
    path = urlparse(url).path
    source = (ROOT/"suite"/path.lstrip("/")).resolve()
    if source.is_relative_to(ROOT/"suite") and source.is_file() and b"reftest-wait" in source.read_bytes():
        args.extend(["--wait-function", WAIT])
    r = subprocess.run(args, timeout=timeout+3, capture_output=True, env={
        **os.environ, "CROWSER_EXTRA_CA_CERTS":str(ROOT/"suite/tools/certs/cacert.pem")})
    if r.returncode:
        raise ValueError(f"PDF exit {r.returncode} "+r.stderr.decode(errors="replace")[:150])
    response = json.loads(r.stdout)
    if response.get("status",0)>=400 or response.get("content_type")!="application/pdf":
        raise ValueError("Failed PDF response")
    pages = []
    pdf = pdfium.PdfDocument(base64.b64decode(response["base64"],validate=True))
    try:
        for i in selected(test.get("page_ranges",{}).get(path),len(pdf)):
            page = pdf[i]
            try:
                width,height = page.get_size()
                if width<=0 or height<=0 or width*height>16_000_000 or len(pages)>=128:
                    raise ValueError("PDF exceeds raster budget")
                bitmap = page.render(scale=96/72)
                try:
                    pages.append(bitmap.to_pil().convert("RGB"))
                finally:
                    bitmap.close()
            finally:
                page.close()
    finally:
        pdf.close()
    if not pages:
        raise ValueError("No selected PDF pages")
    return pages


def tolerance(test, ref):
    fallback = [[0,0],[0,0]]
    for key,bounds in test.get("fuzzy",[]):
        if not key:
            fallback = bounds
        elif ref in (key if isinstance(key,list) else [key]):
            return bounds
    return fallback


def compare(actual,expected,bounds):
    if len(actual)!=len(expected):
        return False
    (low,high),(few,many) = bounds
    for page,ref in zip(actual,expected):
        if page.size!=ref.size:
            return False
        red,green,blue = ImageChops.difference(page,ref).split()
        histogram = ImageChops.lighter(ImageChops.lighter(red,green),blue).histogram()
        pixels = sum(histogram[1:])
        maximum = max(i for i,count in enumerate(histogram) if count)
        if pixels==0 and (low==0 or few==0):
            continue
        if not (low<=maximum<=high and few<=pixels<=many):
            return False
    return True


def check(job):
    engine,test = job
    row = {"id":test["id"],"pass":False}
    start = time.monotonic()
    try:
        if test["scheme"]!="http" or test["www"] or test.get("h3"):
            raise ValueError("Unsupported transport for print executor")
        url = "http://web-platform.test:8000/"+test["id"]
        actual = render(engine,url,test)
        row["pages"] = len(actual)
        row["blank"] = all(im.getextrema()==((255,255),)*3 for im in actual)
        matches, mismatches = [],[]
        for ref,op in test["refs"]:
            if op not in ("==","!="):
                raise ValueError("Unknown print comparison")
            expected = render(engine,urljoin(url,ref),test)
            (matches if op=="==" else mismatches).append(compare(actual,expected,tolerance(test,ref)))
        row["pass"] = bool(test["refs"]) and (not matches or any(matches)) and not any(mismatches)
    except Exception as e:
        row["error"] = str(e).replace(str(ROOT),"<lab>")[:240]
    row["ms"] = round((time.monotonic()-start)*1000)
    return row


def digest(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()


def main():
    if os.getuid()==0:
        raise ValueError("Use isolate.sh as the entry point")
    engine,kind,label,*args = sys.argv[1:]
    if not all(v.replace("-","").replace("_","").isalnum() for v in (label,engine)):
        raise ValueError("Invalid label or binary")
    jobs = int(args[0]) if args else 3
    limit = int(args[1]) if len(args)>1 else 0
    if kind!="print-reftest" or not 1<=jobs<=12 or limit<0 or any(args[2:]):
        raise ValueError("Usage: binary print-reftest label [processes] [limit]")
    prefix = ROOT/"results"/label
    selection = digest("list.json")
    if selection!="e6931b9e9591de9b1d532db2f1baa1276831508f2964be88893190c0b999efc0":
        raise ValueError("Unexpected WPT inventory")
    source = json.loads(Path("list.json").read_bytes())
    tests = [t for t in source["tests"] if t["kind"]==kind]
    if len(tests)!=467:
        raise ValueError("Incomplete print inventory")
    if limit:
        tests=sorted(tests,key=lambda t:hashlib.sha256(t["id"].encode()).digest())[:limit]
    with prefix.with_suffix(".meta.json").open("x") as f:
        json.dump(dict(run=source["run"],pin=source["pin"],selection=selection,engine=engine,
                       group=kind,limit=limit,prefix="",binary=digest(engine),runner=digest(__file__),
                       concurrency=jobs,pdfium=str(pdfium.PDFIUM_INFO)),f,sort_keys=True)
    with prefix.with_suffix(".server.log").open("xb") as log:
        cmd=["./_venv3/bin/python3","wpt","--venv",str(ROOT/"suite/_venv3"),
             "--skip-venv-setup","serve","--config",str(ROOT/"config.json")]
        server = subprocess.Popen(cmd,cwd="suite",env={**os.environ,"PYTHONPATH":str(ROOT/"tlsclose")},
                                  stdout=log,stderr=log)
        try:
            for _ in range(150):
                if server.poll() is not None:
                    raise RuntimeError("WPT server stopped")
                try:
                    with urlopen("http://web-platform.test:8000/resources/testharness.js",timeout=2) as f:
                        if f.status==200:
                            break
                except OSError:
                    time.sleep(0.2)
            else:
                raise RuntimeError("No WPT listener")
            passed = 0
            with prefix.with_suffix(".jsonl").open("x",encoding="utf-8") as out, ProcessPoolExecutor(jobs) as pool:
                for i,row in enumerate(pool.map(check,((engine,t) for t in tests)),1):
                    if server.poll() is not None:
                        raise RuntimeError("WPT server stopped during run")
                    passed += row["pass"]
                    print(json.dumps(row, separators=(",",":")),file=out,flush=True)
                    if i%50==0 or i==len(tests):
                        print("rows",i,"passed",passed,flush=True)
        finally:
            server.terminate()
            try:
                server.wait(4)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()


if __name__=="__main__":
    main()
