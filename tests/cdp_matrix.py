"""Run the unmodified upstream client cases in bounded, fresh client groups.

Use Linux and Node 24. Install the dependencies from tests/cdp/package.json
beside a copy of that directory, outside the Crowser checkout.
"""
import argparse
import collections
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("suite",type=Path)
    parser.add_argument("--node",default="node")
    parser.add_argument("--shards",type=int,default=6)
    parser.add_argument("--timeout",type=int,default=8000)
    parser.add_argument("--out",type=Path,default=Path("bench/cdp.json"))
    args=parser.parse_args()
    results=[]
    args.out.parent.mkdir(exist_ok=True,parents=True)
    with tempfile.TemporaryDirectory() as tmp:
        for n in range(1,args.shards+1):
            filename=Path(tmp)/f"{n}.json"
            command=[args.node,"--max-old-space-size=1024","run.mjs","--browser",str(args.binary.resolve()),
                     "--jobs","4","--shard",f"{n}/{args.shards}","--timeout",str(args.timeout),
                     "--out",str(filename),"--quiet"]
            print(f"Shard {n} of {args.shards}",flush=True)
            with subprocess.Popen(command,cwd=args.suite,start_new_session=True) as proc:
                try:
                    proc.wait(timeout=220)
                finally:
                    # Child servers may still be running if the client failed.
                    try:
                        os.killpg(proc.pid,signal.SIGTERM)
                    except ProcessLookupError:
                        pass
            if not filename.exists():
                raise RuntimeError(f"client did not write shard {n}")
            shard=json.loads(filename.read_text())
            results.extend({k:case[k] for k in ["lib","name","ok"]} for case in shard)
            args.out.write_text(json.dumps(results,indent=1)+"\n")
    counts=collections.Counter((row["lib"],row["ok"]) for row in results)
    for name in sorted({row["lib"] for row in results}):
        print(name,counts[name,True],"passed",counts[name,False],"failed")
    print(sum(r["ok"] for r in results),"of",len(results),"passed")
    if not all(r["ok"] for r in results):
        raise SystemExit(1)


if __name__=="__main__":
    main()
