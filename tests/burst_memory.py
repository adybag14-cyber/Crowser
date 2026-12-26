"""Check Linux RSS after repeated local worker bursts without timing the jobs."""
import argparse
import asyncio
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess

HOST = "127.0.0.1"


def memory(pid):
    values = Path(f"/proc/{pid}/status").read_text().splitlines()
    return int(next(line for line in values if line.startswith("VmRSS:")).split()[1]) * 1024


def snapshot(pid):
    threads = Path(f"/proc/{pid}/task")
    children = set()
    for file in threads.glob("*/children"):
        try:
            children.update(int(n) for n in file.read_text().split())
        except FileNotFoundError:
            pass
    return {"listener_bytes": memory(pid), "workers_bytes": sum(memory(n) for n in children),
            "workers": len(children)}


async def client(reader, writer):
    try:
        for _ in range(5):
            writer.write(b"GET /v1/markdown?html=%3Cp%3EHello%3C/p%3E HTTP/1.1\r\nHost: localhost\r\n\r\n")
            await writer.drain()
            head = await reader.readuntil(b"\r\n\r\n")
            if not head.startswith(b"HTTP/1.1 200 "):
                raise ValueError(head[:96])
            length = int(head.lower().split(b"content-length: ")[1].split(b"\r")[0])
            if b"Hello" not in await reader.readexactly(length):
                raise ValueError("Unexpected page")
    finally:
        writer.close()
        await writer.wait_closed()


async def run(pid, port):
    for _ in range(400):
        try:
            with socket.create_connection((HOST,port),timeout=0.5):
                break
        except OSError:
            await asyncio.sleep(0.025)
    else:
        raise TimeoutError("Server did not start")
    data=[]
    for _ in range(5):
        connections=await asyncio.gather(*(asyncio.open_connection(HOST,port) for _ in range(200)))
        await asyncio.wait_for(asyncio.gather(*(client(*pair) for pair in connections)),45)
        await asyncio.sleep(0.35)
        data.append(snapshot(pid))
    await asyncio.sleep(2)
    return {"bursts":data, "idle":snapshot(pid)}


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--out", type=Path)
    args=parser.parse_args()
    binary=args.binary.resolve()
    with socket.socket() as s:
        s.bind((HOST,0))
        port=s.getsockname()[1]
    env={k:v for k,v in os.environ.items() if k not in ("CROWSER_TOKEN","BLOOD_BROWSER_TOKEN")
         and not k.startswith("MIMALLOC_")}
    with subprocess.Popen([binary,"serve","--host",HOST,"--port",str(port),
                           "--queue","256","--max-pages","5000"],env=env) as proc:
        try:
            result=asyncio.run(run(proc.pid,port))
        finally:
            proc.terminate()
            try:
                proc.wait(5)
            except subprocess.TimeoutExpired:
                proc.kill()
    result.update(sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),requests=5000,clients=200)
    encoded=json.dumps(result,indent=2)
    if args.out:
        args.out.write_text(encoded+"\n")
    print(encoded)


if __name__=="__main__":
    main()
