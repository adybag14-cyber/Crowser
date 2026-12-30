"""Exercise standalone BiDi sessions, realms, typed values and resource cleanup."""
from pathlib import Path
import base64
import struct
import json
import re
import subprocess
import sys
import websocket


def check(binary):
    with subprocess.Popen([binary,"serve","--webdriver","--port=0","--max-sessions=1"],
                          stderr=subprocess.PIPE, text=True) as server:
        try:
            port=re.search(r"http://127\.0\.0\.1:(\d+)",server.stderr.readline())[1]
            ws=websocket.create_connection(f"ws://127.0.0.1:{port}/session",timeout=12,suppress_origin=True)
            seq=0
            events=[]

            def call(method,params=None,error=None):
                nonlocal seq
                seq+=1
                ws.send(json.dumps({"id":seq,"method":method,"params":params if params is not None else {}}))
                while True:
                    msg=json.loads(ws.recv())
                    if msg["type"]=="event":
                        events.append(msg)
                        continue
                    assert msg["id"]==seq,msg
                    if error:
                        assert msg["type"]=="error" and msg["error"]==error,(method,msg)
                        return
                    assert msg["type"]=="success",(method,msg)
                    return msg["result"]

            assert call("session.status")["ready"]
            call("browsingContext.getTree",error="invalid session id")
            caps={"capabilities":{"alwaysMatch":{"browserName":"crowser"}}}
            assert call("session.new",caps)["capabilities"]["browserName"]=="crowser"
            call("session.new",caps,error="session not created")
            assert not call("session.status")["ready"]
            call("session.subscribe",{"events":[]},error="invalid argument")
            subscription=call("session.subscribe",{"events":["browsingContext.contextCreated",
                "browsingContext.contextDestroyed","script.message"]})["subscription"]
            contexts=call("browsingContext.getTree")["contexts"]
            first=contexts[0]["context"]
            assert contexts[0]["parent"] is None
            assert any(e["params"].get("context")==first for e in events)
            group=call("browser.createUserContext")["userContext"]
            manual_group=call("browser.createUserContext",{"proxy":{"proxyType":"manual","httpProxy":"127.0.0.1:80","noProxy":["localhost"]}})["userContext"]
            call("browser.removeUserContext",{"userContext":manual_group})
            for bad_proxy in (
                {"proxyType":"manual","httpProxy":"http://foo"},
                {"proxyType":"manual","httpProxy":"foo:65536"},
                {"proxyType":"manual","socksVersion":5},
                {"proxyType":"pac"},
            ):
                call("browser.createUserContext",{"proxy":bad_proxy},error="invalid argument")
            second=call("browsingContext.create",{"type":"window","userContext":group})["context"]
            assert len(call("browser.getClientWindows")["clientWindows"])==2
            tree=call("browsingContext.getTree",{"root":second,"maxDepth":0})["contexts"][0]
            assert tree["userContext"]==group and tree["children"] is None
            target={"context":second}
            call("browsingContext.navigate",{"context":second,"url":"data:text/html,<p%20id=a>hello</p>","wait":"complete"})
            call("script.evaluate",{"target":target,"expression":"true"},error="invalid argument")

            def evaluate(text,**options):
                return call("script.evaluate",{"target":target,"expression":text,"awaitPromise":True,**options})

            data=evaluate("Promise.resolve([undefined,null,-0,NaN,123n,Infinity,/hello/i])")
            items=data["result"]["value"]
            assert [v["type"] for v in items]==["undefined","null","number","number","bigint","number","regexp"],items
            assert [v["value"] for v in items[2:6]]==["-0","NaN","123","Infinity"]
            assert items[6]["value"]=={"pattern":"hello","flags":"i"}
            assert evaluate("throw new TypeError('stop')")["type"]=="exception"
            cycle=evaluate("(()=>{const x={};x.self=x;return x})()")["result"]
            assert cycle["internalId"]==cycle["value"][0][1]["internalId"]
            obj=evaluate("({n:7})",resultOwnership="root")["result"]
            node=evaluate("document.querySelector('#a')")["result"]
            assert node["type"]=="node" and node["value"]["attributes"]["id"]=="a",node
            params={"target":{"realm":data["realm"]},"functionDeclaration":"function(a,b){return this.n+a+b.textContent}",
                    "this":{"handle":obj["handle"]},"arguments":[{"type":"number","value":3},{"sharedId":node["sharedId"]}],
                    "awaitPromise":False}
            assert call("script.callFunction",params)["result"]["value"]=="10hello"
            call("script.disown",{"target":target,"handles":[obj["handle"]]})
            call("script.callFunction",params,error="no such handle")
            call("script.callFunction",{"target":target,"functionDeclaration":"send=>send('ok')","awaitPromise":True,
                  "arguments":[{"type":"channel","value":{"channel":"test"}}]})
            assert any(e["method"]=="script.message" and e["params"]["data"]["value"]=="ok" for e in events)
            isolated=evaluate("globalThis.privateValue=123",target={"context":second,"sandbox":"isolated"})
            assert isolated["realm"]!=data["realm"]
            assert evaluate("typeof privateValue")["result"]["value"]=="undefined"
            def dimensions(payload):
                data = base64.b64decode(payload["data"],validate=True)
                assert data.startswith(b"\x89PNG"),data[:16]
                return struct.unpack(">II",data[16:24])

            assert dimensions(call("browsingContext.captureScreenshot",dict(target,clip={
                "type":"box","x":0,"y":0,"width":73,"height":39})))==(73,39)
            small=call("browsingContext.captureScreenshot",dict(target,imageSize={"maxWidth":64,"maxHeight":48}))
            assert all(0<n<=limit for n,limit in zip(dimensions(small),(64,48)))
            fallback=call("browsingContext.captureScreenshot",dict(target,format={"type":"image/webp"}))
            assert base64.b64decode(fallback["data"],validate=True).startswith(b"\x89PNG")
            pdf=call("browsingContext.print",dict(target,page={"width":12.7,"height":7.62},
                margin={"top":1.27,"left":1.27,"right":1.27,"bottom":1.27},
                background=True,scale=0.8,shrinkToFit=False))
            assert base64.b64decode(pdf["data"]).startswith(b"%PDF-")
            call("browsingContext.print",dict(target,scale=0),error="invalid argument")
            call("browsingContext.captureScreenshot",dict(target,clip={"type":"box"}),error="invalid argument")
            preload=call("script.addPreloadScript",{
                "functionDeclaration":"send=>{window.early=document.readyState;send({stage:'early'})}",
                "contexts":[second],"arguments":[{"type":"channel","value":{"channel":"boot"}}]})
            call("browsingContext.navigate",dict(target,url="data:text/html,<script>window.observed=early</script>"))
            assert evaluate("observed")["result"]["value"]=="loading"
            assert any(e["method"]=="script.message" and e["params"]["channel"]=="boot" for e in events)
            call("script.removePreloadScript",preload)
            call("script.removePreloadScript",preload,error="no such script")
            call("browsingContext.navigate",dict(target,url="data:text/html,<script>delete window.Promise;delete window.Map;</script>"))
            assert evaluate("typeof early")["result"]["value"]=="undefined"
            assert evaluate("[1,2,3]")["result"]["value"][2]["value"]==3
            # Controller serialization cannot delegate to methods replaced by page code.
            call("browsingContext.navigate",dict(target,url="data:text/html,<p>data</p><script>window.seen=[];const d=Object.defineProperty;Object.defineProperty=(o,k,v)=>{seen.push(k);return d(o,k,v)};Array.prototype.toJSON=()=>null;</script>"))
            data=evaluate("[{a:1},document.querySelector('p')]")["result"]["value"]
            assert data[0]["value"][0][0]=="a" and data[1]["type"]=="node"
            assert evaluate("seen.length")["result"]["value"]==0
            call("browsingContext.navigate",dict(target,url="data:text/html,<iframe srcdoc='child'></iframe>"))
            sub=call("browsingContext.getTree",dict(root=second))["contexts"][0]["children"][0]["context"]
            assert evaluate("frames[0]")["result"]=={"type":"window","value":{"context":sub}}
            nested=evaluate("(()=>{let a=[];for(let i=1;i<100;++i)a=[a];return a})()")["result"]
            for _ in range(99):
                nested=nested["value"][0]
            assert nested=={"type":"array","value":[]}
            call("browser.removeUserContext",{"userContext":group})
            call("browsingContext.getTree",{"root":second},error="no such frame")
            call("browser.removeUserContext",{"userContext":group},error="no such user context")
            call("session.unsubscribe",{"subscriptions":[subscription]})
            call("session.end")
            ws.close()
            print("BiDi user contexts, subscriptions, typed values, handles, nodes and sandbox passed")
        finally:
            server.terminate()


if __name__=="__main__":
    check(str(Path(sys.argv[1]).resolve(strict=True)))
