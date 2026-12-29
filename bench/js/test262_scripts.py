"""Isolated browser regression checks using the script-mode portion of selected Test262 directories."""
import argparse
import base64
import concurrent.futures
import collections
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import yaml

REV = "3bdf15a6e251c469fea90cc613486b84272785a7"
DEFAULT = ("built-ins/ArrayIteratorPrototype", "built-ins/JSON", "language/statements/for-of",
           "built-ins/Array", "built-ins/Iterator")
META = re.compile(r"/\*---(.*?)---\*/", re.S)


def variants(root, directories):
    for prefix in directories:
        folder = root / "test" / prefix
        if not folder.is_dir() or not str(folder.resolve()).startswith(str((root / "test").resolve()) + "/"):
            raise ValueError("Invalid Test262 directory")
        for f in sorted(folder.rglob("*.js")):
            name = str(f.relative_to(root / "test"))
            if name.endswith("_FIXTURE.js"):
                continue
            text = f.read_text(encoding="utf-8")
            match = META.search(text)
            if not match:
                raise ValueError(name)
            meta = yaml.load(match[1], Loader=getattr(yaml,"CSafeLoader",yaml.SafeLoader))
            flags = meta.get("flags",[])
            negative = meta.get("negative",{})
            why = next((f for f in ("module","async","raw") if f in flags), None)
            if "$262." in text:
                why = why or "host"
            if negative and negative.get("phase") != "runtime":
                why = why or "early-negative"
            helpers = ["sta.js","assert.js", *meta.get("includes",[])]
            if any(Path(h).name != h for h in helpers):
                raise ValueError(name)
            harness = "\n".join((root / "harness" / h).read_text(encoding="utf-8") for h in helpers)
            if "$262." in harness:
                why = why or "host"
            # Run the shared harness as a classic script. An indirect eval
            # would discard its top-level lexical bindings, including ctors.
            tag = "<!doctype html><meta charset=utf-8><script src='data:text/javascript;base64," + base64.b64encode(harness.encode("utf8")).decode("ascii") + "'></script>"
            for mode in ("strict","sloppy"):
                if (mode=="strict" and "noStrict" in flags) or (mode=="sloppy" and "onlyStrict" in flags):
                    continue
                if "module" in flags and mode=="sloppy":
                    continue
                source = ('"use strict";\n' if mode=="strict" else "") + text
                script = "(()=>{const run=(0,eval);if(typeof assert!=='function')return ['harness'];try{run("+json.dumps(source)+");"
                script += "return ['ok']}catch(e){return ['threw',String(e?.constructor?.name),String(e?.message||e).slice(0,180)]}})()"
                if max(len(tag),len(script.encode("utf8"))) >= 125000:
                    why = why or "command-length"
                yield name,mode,tag,script,negative.get("type"),why


def check(binary, case):
    name,mode,tag,script,negative,why = case
    if why:
        return [name,mode,"skip",why]
    cmd = ["/usr/bin/prlimit","--as=1073741824",str(binary),"eval","--html",tag,
           "--timeout","4500","--json","--script",script]
    try:
        result = subprocess.run(cmd,capture_output=True,timeout=8)
        if result.returncode:
            return [name,mode,"exit",result.returncode]
        row = json.loads(result.stdout).get("data")
        if not isinstance(row,list) or not row:
            return [name,mode,"invalid"]
        if row[0]=="harness":
            return [name,mode,"harness"]
        good = row[0]=="ok" if not negative else row[:2]==["threw",negative]
        if good:
            return [name,mode,"pass"]
        return [name,mode,"fail",row]
    except subprocess.TimeoutExpired:
        return [name,mode,"timeout"]
    except (ValueError,AttributeError):
        return [name,mode,"invalid"]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("binary",type=Path)
    p.add_argument("suite",type=Path)
    p.add_argument("out",type=Path)
    p.add_argument("directories",nargs="*")
    p.add_argument("--jobs",type=int,default=6)
    args=p.parse_args()
    if os.geteuid()==0 or any(line.split()[1]=="00000000" for line in Path("/proc/net/route").read_text().splitlines()[1:]):
        p.error("Use a disposable unprivileged loopback environment")
    if args.out.exists():
        p.error("Use a new result path")
    binary=args.binary.resolve()
    cases=list(variants(args.suite,args.directories or DEFAULT))
    if len({r[:2] for r in cases}) != len(cases) or not cases:
        raise ValueError("Missing or overlapping selection")
    print(len(cases),"variants",flush=True)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        rows=list(pool.map(lambda r: check(binary,r),cases))
    result={"suite":REV,"engine":hashlib.sha256(binary.read_bytes()).hexdigest(),
            "driver":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),"rows":rows}
    print(collections.Counter(r[2] for r in rows))
    print("skip reasons",collections.Counter(r[3]for r in rows if r[2]=="skip"))
    with gzip.open(args.out,"xt",encoding="utf8") as f:
        json.dump(result,f,separators=(",",":"))


if __name__=="__main__":
    main()
