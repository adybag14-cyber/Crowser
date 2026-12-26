"""Exercise browser state and agent tools over loopback without credentials."""
import base64
import contextlib
import http.client
import http.server
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import threading
import urllib.parse

binary = Path(sys.argv[1]).resolve()
env = {k:v for k,v in os.environ.items()
       if not k.endswith(("_API_KEY", "_TOKEN")) and not k.startswith("BLOOD_BROWSER_")}


class Fixture(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        if self.path == "/set":
            self.send_header("Set-Cookie", "choice=mint; Path=/")
        self.end_headers()
        if self.path == "/cookies":
            self.wfile.write(self.headers.get("Cookie","none").encode())
            return
        self.wfile.write(b"""<title>Store</title><h1>Mint</h1>
            <input id=q><button onclick="document.querySelector('h1').textContent=document.getElementById('q').value">Save</button>
            <script>document.querySelector('h1').dataset.ready='1'</script>""")

    def do_POST(self):
        # Simulated Chat Completions provider. Its second response depends
        # on the first response's tool call having reached the DOM.
        req = json.loads(self.rfile.read(int(self.headers["content-length"])))
        assert self.path == "/v1/chat/completions" and req["model"] == "fixture"
        assert "authorization" not in self.headers
        assert all(t["function"]["name"] != "evaluate" for t in req["tools"])
        if req["messages"][-1]["role"] == "user":
            msg = {"role":"assistant","tool_calls":[{"id":"read","type":"function",
                   "function":{"name":"extract","arguments":json.dumps({"schema":{"title":"h1"}})}}]}
        else:
            last = req["messages"][-1]
            assert last["role"] == "tool" and last["tool_call_id"] == "read"
            msg = {"role":"assistant","content":json.loads(last["content"])["title"]}
        self.send_response(200)
        self.send_header("Content-Type","application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"choices":[{"message":msg}]}).encode())


def call(*args,success=True):
    p = subprocess.run([binary,*args],capture_output=True,timeout=20,env=env)
    assert (p.returncode == 0) == success, (p.returncode,p.stderr[:300])
    return p.stdout


@contextlib.contextmanager
def server(*args):
    with subprocess.Popen([binary,"serve","--port","0",*args],stderr=subprocess.PIPE,
                          env=env,text=True) as proc:
        try:
            port = int(re.search(r"127\.0\.0\.1:(\d+)",proc.stderr.readline())[1])
            yield port
        finally:
            proc.terminate()
            proc.wait(timeout=10)


def test_jobs(url):
    with server("--workers","1","--max-pages","2","--token","local-test","--allow-private-networks") as port:
        def request(name,data,expected=200,token="local-test"):
            conn = http.client.HTTPConnection("127.0.0.1",port,timeout=8)
            try:
                conn.request("POST","/v1/"+name,json.dumps(data),{
                    "Authorization":"Bearer "+token,"Content-Type":"application/json"})
                r = conn.getresponse()
                body = r.read()
                assert r.status == expected, (r.status,body[:200])
                return body
            finally:
                conn.close()
        request("text",{"html":"hello"},401,"wrong")
        request("html",{"url":"file:///not-available"},403)
        request("html",{"url":url+"/set","session":"first"})
        assert request("text",{"url":url+"/cookies","session":"other"}) == b"none"
        assert request("text",{"url":url+"/cookies","session":"first"}) == b"choice=mint"
        assert json.loads(request("evaluate",{"url":url,"script":"document.title"})) == "Store"
        v = json.loads(request("render",{"html":"<h1>Hello</h1>","outputs":["html","screenshot","text"]}))
        assert base64.b64decode(v["screenshot"]["base64"])[1:4] == b"PNG" and v["text"] == "Hello"
    print("HTTP authentication, file policy, workers and session cookies passed")


def test_agent(url):
    with tempfile.TemporaryDirectory() as tmp:
        path=Path(tmp)/"actions.js"
        path.write_text("""await page.goto(%s);
            await page.fill('#q','Tea');
            await page.click('button');
            await page.screenshot('page.png');
            return [await page.evaluate(()=>document.title),await page.extract({name:'h1'})];"""%json.dumps(url))
        out=call("run",path,"--allow-private-networks","--download-dir",tmp)
        assert json.loads(out)==["Store",{"name":"Tea"}]
        assert (Path(tmp)/"page.png").read_bytes()[1:4] == b"PNG"
        call("run",path,"--tools","tabs",success=False)
        call("run",path,success=False)
        manual=["agent","--url",url,"--allow-private-networks","--download-dir",tmp]
        result=call(*manual,"--no-llm","--task",'/extract {"title":"h1"}',"--save","replay.js")
        assert json.loads(result)=={"title":"Mint"}
        assert json.loads(call("run",Path(tmp)/"replay.js","--allow-private-networks"))=={"title":"Mint"}
        model=call(*manual,"--task","Read the title","--model","fixture","--provider","compatible",
                   "--base-url",url+"/v1")
        assert model.strip()==b"Mint"
    print("Saved scripts, tool filtering, agent replay and a local model fixture passed")


if __name__=="__main__":
    with http.server.ThreadingHTTPServer(("127.0.0.1",0),Fixture) as site:
        threading.Thread(target=site.serve_forever,daemon=True).start()
        try:
            base="http://127.0.0.1:%d" % site.server_port
            test_jobs(base)
            test_agent(base)
        finally:
            site.shutdown()
