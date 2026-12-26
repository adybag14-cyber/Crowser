"""Run the original upstream CDP scripts in separate groups on Linux.

This runs the unmodified case bodies and fixture server. A client exhausting
its memory or time allowance is retried in smaller groups, down to one case.
Only the final attempt for each case is included in the report.
"""
import argparse
import collections
import json
import math
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time


def cases_in_order(node, suite):
    script = """
    const tests = [];
    for (const lib of ['puppeteer','playwright','protocol']) {
      const { cases } = await import('./cases-'+lib+'.mjs');
      for (const test of cases) tests.push({lib,name:test.name});
    }
    console.log(JSON.stringify(tests));
    """
    return json.loads(subprocess.check_output(
        [node, "--input-type=module", "-e", script], cwd=suite))


def bounded_client(command, suite, max_seconds, rss_limit):
    with subprocess.Popen(command, cwd=suite, start_new_session=True) as proc:
        reason = "client exit"
        try:
            deadline = time.monotonic() + max_seconds
            while proc.poll() is None:
                if time.monotonic() >= deadline:
                    reason = "client time limit"
                    break
                # Buffers and native libraries are outside V8's heap limit.
                try:
                    status = Path(f"/proc/{proc.pid}/status").read_text()
                except (FileNotFoundError, ProcessLookupError):
                    break
                rss = next((int(l.split()[1]) for l in status.splitlines()
                            if l.startswith("VmRSS:")), 0)
                if rss > rss_limit * 1024:
                    reason = "client RSS limit"
                    break
                time.sleep(0.3)
        finally:
            # Each subprocess gets a dedicated group, including any test
            # servers that the upstream runner couldn't shut down on error.
            try:
                os.killpg(proc.pid, signal.SIGTERM)
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        return reason


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("suite", type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--shards", type=int, default=6)
    parser.add_argument("--timeout", type=int, default=8000)
    parser.add_argument("--rss-mb", type=int, default=1152)
    parser.add_argument("--out", type=Path, default=Path("bench/cdp.json"))
    args = parser.parse_args()
    if args.shards < 1 or args.timeout < 1500:
        parser.error("use positive shards and a per-case timeout of at least 1500 ms")
    cases = cases_in_order(args.node, args.suite)
    args.out.parent.mkdir(exist_ok=True, parents=True)
    pending = collections.deque((n,args.shards) for n in range(args.shards))
    results = []
    with tempfile.TemporaryDirectory() as tmp:
        while pending:
            first, stride = pending.popleft()
            group = cases[first::stride]
            if not group:
                continue
            filename = Path(tmp)/f"{first+1}-{stride}.json"
            spec = f"{first+1}/{stride}"
            command = [args.node, "--max-old-space-size=768", "run.mjs",
                       "--browser", str(args.binary.resolve()), "--jobs", "4",
                       "--shard", spec, "--timeout", str(args.timeout),
                       "--out", str(filename), "--quiet"]
            print(f"Shard {spec}, {len(group)} cases", flush=True)
            reason = bounded_client(command, args.suite,
                                    30 + math.ceil(len(group)*args.timeout/2500),
                                    args.rss_mb)
            if not filename.exists():
                if len(group) > 1:
                    pending.extend([(first, stride*2), (first+stride, stride*2)])
                    print(f"{reason}, retrying this group in two parts", flush=True)
                    continue
                results.append({**group[0], "ok":False, "reason":reason})
            else:
                shard = json.loads(filename.read_text())
                assert len(shard) == len(group), spec
                results.extend({k:case[k] for k in ["lib","name","ok"]} for case in shard)
            args.out.write_text(json.dumps(results,indent=1)+"\n")
    names = lambda rows: collections.Counter((r["lib"],r["name"]) for r in rows)
    if names(results) != names(cases):
        raise RuntimeError("incomplete case inventory")
    counts = collections.Counter((row["lib"],row["ok"]) for row in results)
    for name in sorted({row["lib"] for row in results}):
        print(name,counts[name,True],"passed",counts[name,False],"failed")
    print(sum(r["ok"] for r in results),"of",len(results),"passed")
    if not all(r["ok"] for r in results):
        raise SystemExit(1)


if __name__=="__main__":
    main()
