"""Select WPT ids from the upstream manifest. Do this before running either browser."""
import argparse
import collections
import hashlib
import json
import re
from pathlib import Path

PIN = "38815ba225aac5315b7a87d3f9e300f48053e2e7"
# Match the source directories and stable exclusions in Blood's tests/lab/wpt.json.
ROOTS = """dom html css url encoding streams storage webstorage workers fetch xhr
custom-elements shadow-dom intersection-observer resize-observer performance-timeline
user-timing hr-time FileAPI webmessaging websockets eventsource domparsing domxpath
selection geometry cookies x-frame-options content-security-policy/frame-ancestors""".split()
SKIP = """css/css-paint-api css/css-layout-api css/css-animation-worklet css/css-image-animation
html/user-activation fetch/private-network-access fetch/local-network-access fetch/fetch-later""".split()


def under(path, root):
    return path == root or path.startswith(root+"/")


def leaves(node, prefix=""):
    for name,value in node.items():
        path=prefix+name
        if isinstance(value,list):
            for fields in value[1:]:
                yield path,fields
        else:
            yield from leaves(value,path+"/")


def main():
    p=argparse.ArgumentParser()
    p.add_argument("manifest",type=Path)
    p.add_argument("output",type=Path)
    args=p.parse_args()
    data=json.loads(args.manifest.read_text())["items"]
    tests=[]
    counts=collections.Counter()
    for kind in ["testharness","reftest","crashtest"]:
        for path,fields in leaves(data[kind]):
            if not any(under(path,r) for r in ROOTS):
                continue
            id=fields[0] or path
            meta=fields[-1]
            if (any(under(path,r) for r in SKIP) or meta.get("testdriver") or
                re.search(r"\.tentative\b|/tentative/",path) or "shadowrealm" in id or
                re.search(r"wpt_flags=(websocket-h3|webtransport-h3)",id)):
                continue
            counts[kind]+=1
            flags=set(id.split("?")[0].split("/")[-1].split(".")[1:])
            flags.update(re.findall(r"[?&]wpt_flags=([\w-]+)",id))
            scheme="https" if flags.intersection({"https","h2","serviceworker","serviceworker-module"}) else "http"
            if scheme=="https":
                counts[kind+"_secure"]+=1
            entry=dict(id=id,kind=kind,scheme=scheme,long=meta.get("timeout")=="long",www="www" in flags)
            if kind=="reftest":
                entry.update(refs=fields[1],fuzzy=meta.get("fuzzy",[]))
            tests.append(entry)
    tests.sort(key=lambda t:(t["kind"],t["id"]))
    assert len(tests)==len({(t["kind"],t["id"]) for t in tests})
    out=json.dumps(dict(pin=PIN,counts=counts,tests=tests),separators=(",",":"),sort_keys=True)
    args.output.write_text(out)
    print(dict(counts),hashlib.sha256(out.encode()).hexdigest())


if __name__=="__main__":
    main()
