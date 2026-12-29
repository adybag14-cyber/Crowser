"""Run the async Array.fromAsync cases separately from the synchronous Test262 totals."""
import argparse
import base64
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import yaml

from test262_scripts import META, REV

PREFIX = "built-ins/Array/fromAsync"
DONE = "Test262:AsyncTestComplete"
SETUP = """<!doctype html><meta charset=utf-8><script>
globalThis.__asyncMessages=[];
globalThis.print = s => __asyncMessages.push(String(s));
addEventListener('error', e=>__asyncMessages.push('Error: '+e.message));
addEventListener('unhandledrejection',e=>__asyncMessages.push('Rejection: '+String(e.reason)));
</script>"""


def tag(text):
    data = base64.b64encode(text.encode("utf8")).decode("ascii")
    return "<script src='data:text/javascript;base64," + data + "'></script>"


def cases(root):
    for file in sorted((root / "test" / PREFIX).rglob("*.js")):
        if file.name.endswith("_FIXTURE.js"):
            continue
        text = file.read_text(encoding="utf8")
        meta = yaml.safe_load(META.search(text)[1])
        flags = set(meta.get("flags", []))
        if "async" not in flags:
            continue
        if flags - {"async","onlyStrict","noStrict"} or meta.get("negative") or "$262." in text:
            raise ValueError(f"Unsupported async test kind in {file}")
        helpers = ["sta.js","assert.js","doneprintHandle.js",*meta.get("includes", [])]
        if any(Path(h).name != h for h in helpers):
            raise ValueError("Invalid helper path")
        harness = "\n".join((root / "harness" / name).read_text(encoding="utf8") for name in helpers)
        for mode in ("strict","sloppy"):
            if ("onlyStrict" in flags and mode=="sloppy") or ("noStrict" in flags and mode=="strict"):
                continue
            source = ('"use strict";\n' if mode=="strict" else "") + text
            html = SETUP + tag(harness) + tag(source)
            if len(html) > 125000:
                raise ValueError("HTML exceeds process argument budget")
            yield str(file.relative_to(root / "test")), mode, html


def execute(binary, case):
    name, mode, html = case
    cmd = ["/usr/bin/prlimit","--as=1073741824",str(binary),"eval","--html",html,"--timeout","4500",
           "--wait-function","globalThis.__asyncMessages.length!==0","--script","globalThis.__asyncMessages","--json"]
    try:
        p = subprocess.run(cmd,capture_output=True,timeout=8)
        if p.returncode:
            return [name,mode,"exit",p.returncode,p.stdout.decode(errors="replace")[:140]]
        data = json.loads(p.stdout)["data"]
        if data == [DONE]:
            return [name,mode,"pass"]
        return [name,mode,"fail",str(data)[:250]]
    except subprocess.TimeoutExpired:
        return [name,mode,"timeout"]
    except (ValueError,KeyError,TypeError):
        return [name,mode,"invalid"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary",type=Path)
    parser.add_argument("suite",type=Path)
    parser.add_argument("out",type=Path)
    parser.add_argument("--jobs",type=int,default=4)
    args = parser.parse_args()
    if os.getuid()==0 or any(line.split()[1]=="00000000" for line in
                              Path("/proc/net/route").read_text().splitlines()[1:]):
        raise RuntimeError("Run unprivileged in the isolated loopback lab")
    selected = list(cases(args.suite))
    if len(selected)!=184 or len(set(row[:2] for row in selected))!=184:
        raise ValueError("Expected exactly the pinned 184 async variants")
    binary=args.binary.resolve()
    with ThreadPoolExecutor(args.jobs) as pool:
        rows=list(pool.map(lambda case: execute(binary,case),selected))
    result={"suite":REV,"engine":hashlib.sha256(binary.read_bytes()).hexdigest(),
            "driver":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),"rows":rows}
    with gzip.open(args.out,"xt",encoding="utf8") as f:
        json.dump(result,f,separators=(",",":"))
    print(Counter(row[2] for row in rows))
    for r in [row for row in rows if row[2]!="pass"][:6]:
        print(r[0].split("/")[-1],r[1],str(r[2:])[:100])


if __name__ == "__main__":
    main()
