"""Render the Unicode 17 letter inventory through one local MCP session.

Each batch is checked independently. Reuse a directory only with identical
inputs. The run can stop between pages by creating a PAUSE file there.
"""
from argparse import ArgumentParser
import base64
import gzip
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import html
import io
import json
from pathlib import Path
import subprocess
from threading import Thread
from collections import defaultdict

from PIL import Image

from font_locales import UCD, letters, ranges, digest, outline, table, CONTROLS, COLS, ROWS, CELL


def page(batch):
    parts = ["<!doctype html><meta charset=utf-8><style>body{margin:0;background:white}",
             "span{position:absolute;display:block;overflow:hidden;color:black;",
             "font:28px/48px sans-serif;text-align:center;width:48px;height:48px}</style>"]
    for index,char in enumerate(CONTROLS+list(batch)):
        y,x = divmod(index,COLS)
        parts.append(f'<span style="left:{x*CELL}px;top:{y*CELL}px">{html.escape(char)}</span>')
    return "".join(parts).encode("utf8")


class Fixture(BaseHTTPRequestHandler):
    def log_message(self,*_):
        pass

    def do_GET(self):
        if self.path != self.server.path:
            self.send_error(404)
            return
        body = self.server.body
        self.send_response(200)
        self.send_header("Content-Type","text/html; charset=utf-8")
        self.send_header("Content-Length",str(len(body)))
        self.send_header("Cache-Control","no-store")
        self.end_headers()
        self.wfile.write(body)


def render(binary,inventory,out):
    total=len(inventory)
    step=COLS*ROWS-len(CONTROLS)
    captures={}
    width,height=COLS*CELL,ROWS*CELL
    args=[binary,"mcp","--allow-private-networks","--tools","goto,screenshot",
          "--window-size",f"{width}x{height}"]
    with ThreadingHTTPServer(("127.0.0.1",0),Fixture) as host, subprocess.Popen(
            args,stdin=subprocess.PIPE,stdout=subprocess.PIPE) as browser:
        host.path=None
        Thread(target=host.serve_forever,daemon=True).start()
        url=f"http://127.0.0.1:{host.server_port}"
        seq=0
        def send(method,payload):
            nonlocal seq
            seq+=1
            data=dict(jsonrpc="2.0",id=seq,method=method,params=payload)
            browser.stdin.write((json.dumps(data)+"\n").encode())
            browser.stdin.flush()
            line=browser.stdout.readline()
            if not line:
                raise RuntimeError("MCP server exited early")
            response=json.loads(line)
            if response.get('id')!=seq or 'error'in response or response['result'].get('isError'):
                raise RuntimeError(str(response)[:300])
            return response['result']
        try:
            send('initialize',dict(protocolVersion='2025-11-25',capabilities={},
                 clientInfo={"name":"unicode-letter-survey","version":"1"}))
            browser.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
            for start in range(0,total,step):
                if (out/"PAUSE").exists():
                    print("Paused after",len(captures),"letters",flush=True)
                    return None
                batch=inventory[start:start+step]
                archive=out/f"page-{start:06d}.json.gz"
                if archive.exists():
                    data=json.loads(gzip.decompress(archive.read_bytes()))
                    assert list(data)==batch
                else:
                    host.body=page(batch)
                    host.path="/letters/"+str(start)
                    send("tools/call",dict(name="goto",arguments={"url":url+host.path}))
                    image=send("tools/call",dict(name="screenshot",arguments={}))
                    item,=[r for r in image["content"] if r["type"]=="image"]
                    im=Image.open(io.BytesIO(base64.b64decode(item["data"]))).convert("RGB")
                    assert im.size==(width,height)
                    controls={outline(im,i)for i in range(len(CONTROLS))}|{""}
                    data={}
                    for i,ch in enumerate(batch,len(CONTROLS)):
                        ink=outline(im,i)
                        data[ch]="" if ink in controls else ink
                    with archive.open("xb")as f:
                        f.write(gzip.compress(json.dumps(data,ensure_ascii=False).encode("utf8"),mtime=0))
                captures.update(data)
                if start%(step*10)==0 or len(captures)==total:
                    print('Checked',len(captures),'of',total,'visible',sum(map(bool,captures.values())),flush=True)
        finally:
            browser.stdin.close()
            try:
                browser.wait(timeout=4)
            except subprocess.TimeoutExpired:
                browser.kill()
                browser.wait()
            host.shutdown()
    return captures


def main():
    p=ArgumentParser()
    p.add_argument("binary",type=lambda q:Path(q).resolve())
    p.add_argument("ucd",type=Path)
    p.add_argument("out",type=Path)
    p.add_argument("--font-set",required=True,help="Identifier for the same font inventory across restarts")
    args=p.parse_args()
    for path,expected in UCD.items():
        assert digest(args.ucd/path)==expected
    letters_set=letters(args.ucd/"UnicodeData.txt")
    script={chr(i):s for a,b,s in ranges(args.ucd/"Scripts.txt")
            for i in range(a,b+1) if i in letters_set}
    assert len(script)==len(letters_set)==145672
    manifest=dict(binary=digest(args.binary),driver=digest(Path(__file__)),
                  helper=digest(Path(__file__).with_name("font_locales.py")),ucd=UCD,fonts=args.font_set)
    args.out.mkdir(exist_ok=True)
    header=args.out/"inputs.json"
    if header.exists():
        assert json.loads(header.read_bytes())==manifest
    else:
        header.write_text(json.dumps(manifest,indent=2)+"\n",encoding="utf8")
    observed=render(args.binary,sorted(script),args.out)
    if observed is None:
        return
    assert observed.keys()==script.keys()
    groups=defaultdict(list)
    for ch,shape in observed.items():
        groups[script[ch]].append(shape)
    rows=[[name,len(v),sum(map(bool,v)),len(set(v)-{""})] for name,v in sorted(groups.items())]
    table(args.out/"scripts.csv",["script","letters","ink","distinct_outlines"],rows)
    table(args.out/"missing.csv",["script","codepoint"],([script[c],f"U+{ord(c):04X}"] for c,h in observed.items() if not h))
    with (args.out/"letters.json.gz").open("xb") as f:
        f.write(gzip.compress(json.dumps(observed,ensure_ascii=False).encode("utf8"),mtime=0))
    print("Total letters",len(observed),"ink",sum(map(bool,observed.values())),"scripts",len(rows))


if __name__=="__main__":
    main()
