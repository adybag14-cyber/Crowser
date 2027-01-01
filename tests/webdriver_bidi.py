"""Exercise standalone BiDi sessions, realms, typed values and resource cleanup."""
from pathlib import Path
import base64
import http.client
import struct
import json
import re
import subprocess
import sys
import websocket
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread


INVALID = "invalid argument"


def string(value):
    return {"type": "string", "value": value}


def check_storage(call, context, group):
    cookie = {"name": "foo", "domain": "example.org",
              "value": {"type": "base64", "value": "YmFy"}, "secure": True,
              "sameSite": "strict", "httpOnly": True, "expiry": 2200000000.0}
    key = {"type": "storageKey", "userContext": group}
    partition = {"type": "context", "context": context}
    result = call("storage.setCookie", {"cookie": cookie, "partition": partition})
    assert result["partitionKey"] == {"userContext": group}
    assert call("storage.getCookies")["cookies"] == []
    origin = dict(key, sourceOrigin="https://example.org")
    assert not call("storage.getCookies", {"partition": origin})["cookies"]
    entries = call("storage.getCookies", {"partition": key,
                   "filter": {"size": 6, "sameSite": "strict", "value": string("bar")}})["cookies"]
    assert len(entries) == 1 and entries[0]["path"] == "/" and entries[0]["httpOnly"]
    for method in ("storage.getCookies", "storage.deleteCookies", "storage.setCookie"):
        params = {"cookie": cookie} if method.endswith("setCookie") else {}
        for part in (None, [], False, {}, {"type": "other"}, dict(key, sourceOrigin=1),
                     dict(key, userContext=[]), dict(partition, context=False)):
            call(method, dict(params, partition=part), INVALID)
        call(method, dict(params, partition=dict(key, userContext="none")), "no such user context")
        call(method, dict(params, partition=dict(partition, context="none")), "no such frame")
        for field, bad in (("domain", []), ("name", 1), ("path", None), ("secure", 1),
                           ("httpOnly", "true"), ("expiry", False), ("expiry", -1),
                           ("expiry", 1.2), ("expiry", 2**53), ("sameSite", "LAX"),
                           ("value", None), ("value", {}), ("value", string(False)),
                           ("value", {"type": "base64", "value": "!!"})):
            arg = {"cookie": {**cookie, field: bad}} if params else {"filter": {field: bad}}
            call(method, dict(arg, partition=key), INVALID)
        if not params:
            for bad in (None, -1, 0.1, 2**53, True):
                call(method, {"partition": key, "filter": {"size": bad}}, INVALID)
    call("storage.deleteCookies", {"partition": key, "filter": {"name": "other"}})
    assert call("storage.getCookies", {"partition": key})["cookies"] == entries
    call("storage.deleteCookies", {"partition": partition, "filter": {"name": "foo"}})
    assert call("storage.getCookies", {"partition": key})["cookies"] == []


def check_emulation(call, context, evaluate):
    targets = {"contexts": [context]}
    cases = [
        ("setLocaleOverride", "locale", "fr-FR", ["en_US", "x-", 3, "en--US"]),
        ("setTimezoneOverride", "timezone", "UTC", ["Europe/Bielefeld", "+1:00", True]),
        ("setForcedColorsModeThemeOverride", "theme", "dark", [0, True, "auto", []]),
        ("setTouchOverride", "maxTouchPoints", 3.0, [True, -1, 0.5, 2**53]),
        ("setScreenSettingsOverride", "screenArea", {"width": 400.0, "height": 600.0},
         [{}, [], {"width": 1, "height": False}]),
        ("setScreenOrientationOverride", "screenOrientation",
         {"natural": "portrait", "type": "landscape-primary"}, [{}, 1, {"natural": "portrait"}]),
        ("setUserAgentOverride", "userAgent", "CrowserTest", [1, False, []]),
        ("setNetworkConditions", "networkConditions", {"type": "offline"}, ["offline", {}]),
        ("setMediaFeaturesOverride", "features", {"prefers-color-scheme": "dark"},
         [{"unknown": "value"}, {"color": False}, {"color": -1}, []]),
        ("setScriptingEnabled", "enabled", False, [True, "false", 0]),
        ("setScrollbarTypeOverride", "scrollbarType", "overlay", [True, "other"]),
        ("setTextLayoutModeOverride", "textLayoutMode", "mobile", [0, "unknown"]),
        ("setViewportMetaOverride", "viewportMeta", True, [False, 1]),
        ("setGeolocationOverride", "coordinates", {"latitude": 1, "longitude": 2},
         [False, {}, {"latitude": 91, "longitude": 1}, {"latitude": 1, "longitude": -181},
          {"latitude": 0, "longitude": 0, "altitudeAccuracy": 1},
          {"latitude": 0, "longitude": 0, "heading": 360}]),
    ]
    expected = {
        "locale": ("navigator.language", "fr-FR"),
        "maxTouchPoints": ("navigator.maxTouchPoints", 3),
        "screenArea": ("screen.width", 400),
        "screenOrientation": ("screen.orientation.angle", 90),
        "userAgent": ("navigator.userAgent", "CrowserTest"),
        "networkConditions": ("navigator.onLine", False),
        "features": ("matchMedia('(prefers-color-scheme: dark)').matches", True),
    }
    for suffix, field, value, bad_values in cases:
        method = "emulation." + suffix
        call(method, targets, INVALID)
        for bad in bad_values:
            call(method, {field: bad, **targets}, INVALID)
        for scope in ({"contexts": []}, {"contexts": [42]}, {"userContexts": "x"},
                      {"userContexts": []}, {**targets, "userContexts": ["default"]}):
            call(method, {field: value, **scope}, INVALID)
        call(method, {field: value, "contexts": ["missing"]}, "no such frame")
        call(method, {field: value, "userContexts": ["missing"]}, "no such user context")
        call(method, {field: value, **targets})
        if field in expected:
            expression, wanted = expected[field]
            assert evaluate(expression)["result"]["value"] == wanted, field
        call(method, {field: None, **targets})
    hints = "userAgentClientHints.setClientHintsOverride"
    call(hints, {**targets, "clientHints":{"brands":[{"brand":"bad"}]}}, INVALID)
    call(hints, {**targets, "clientHints":{"mobile":True, "platform":"test"}})
    assert evaluate("navigator.userAgentData.platform")["result"]["value"] == "test"
    call(hints, {**targets, "clientHints":None})
    call("emulation.setTimezoneOverride", {**targets,"timezone":"America/New_York"})
    call("emulation.setTimezoneOverride", {**targets,"timezone":None})
    call("emulation.setScriptingEnabled", {"enabled": False}, INVALID)
    call("emulation.setGeolocationOverride", {"coordinates": None,
         "error": {"type": "positionUnavailable"}}, INVALID)
    permission = {"descriptor": {"name": "geolocation"}, "state": "granted",
                  "origin": "https://example.org"}
    call("permissions.setPermission", permission)
    for name in permission:
        call("permissions.setPermission", {**permission, name: False}, INVALID)


def check_network_errors(call):
    for name in ("continueRequest", "continueResponse", "continueWithAuth",
                 "provideResponse", "failRequest"):
        method = "network." + name
        valid = {"request": "missing"}
        if name == "continueWithAuth":
            valid["action"] = "default"
            call(method, dict(valid, action="invalid"), INVALID)
            for credentials in ({}, False, {"type":"password","username":"x","password":1}):
                call(method, dict(valid, action="provideCredentials", credentials=credentials), INVALID)
        call(method, valid, "no such request")
        for bad in (False, None, 1, [], {}):
            call(method, dict(valid, request=bad), INVALID)
        if name in ("failRequest", "continueWithAuth"):
            continue
        for field in ("headers", "cookies"):
            for bad in (True, "x", {}, [False], [{}], [{"name":2,"value":string("x")}],
                        [{"name":"x","value":string([])}], [{"name":"x","value":{"type":"invalid"}}]):
                call(method, {**valid, field: bad}, INVALID)
        if name != "continueResponse":
            call(method, dict(valid, body={"type":"base64","value":"%"}), INVALID)
        if name != "continueRequest":
            for code in (False, -1, 1.2, "200", 600):
                call(method, dict(valid, statusCode=code), INVALID)
            for field, value in (("maxAge", 4.3), ("domain", []), ("expiry", 0),
                                 ("secure", 0), ("sameSite", "bad")):
                call(method, dict(valid, cookies=[{"name":"a","value":string("b"),field:value}]), INVALID)
        else:
            for bad in ("", "bad verb", "GÉT"):
                call(method, dict(valid, method=bad), INVALID)
            call(method, dict(valid, url="#relative"), INVALID)
    for phases in ([], None, [True], ["responseCompleted"]):
        call("network.addIntercept", {"phases":phases}, INVALID)
    for key, bad in (("hostname", "a:b"), ("port", "65536"), ("protocol", "h#"),
                     ("search", "#"), ("pathname", "path?")):
        call("network.addIntercept", {"phases":["beforeRequestSent"],
             "urlPatterns":[{"type":"pattern", key:bad}]}, INVALID)
    for method, arg in (("network.setExtraHeaders", {"headers":[]}),
                        ("network.setCacheBehavior", {"cacheBehavior":"bypass"}),
                        ("network.addDataCollector", {"dataTypes":["response"],"maxEncodedDataSize":100})):
        call(method, dict(arg, contexts=[]), INVALID)
        call(method, dict(arg, contexts=["unknown"]), "no such frame")
    for name, value in (("", "x"), ("a:b","x"), ("X"," x"), ("X","x\n"), ("X","x\x00")):
        call("network.setExtraHeaders", {"headers":[{"name":name,"value":string(value)}]}, INVALID)
    for bad in (False, 0, -1, 2**53, 1.1):
        call("network.addDataCollector", {"dataTypes":["request"],"maxEncodedDataSize":bad}, INVALID)
    call("network.setCacheBehavior", {"cacheBehavior":"incorrect"}, INVALID)
    call("network.removeIntercept", {"intercept":"missing"}, "no such intercept")
    call("network.removeDataCollector", {"collector":"missing"}, "no such network collector")
    for method in ("network.getData", "network.disownData"):
        call(method, {"request":"x","dataType":"invalid"}, INVALID)
        call(method, {"request":"x","dataType":"response","collector":"x"}, "no such network collector")
        call(method, {"request":"x","dataType":"response","disown":True}, INVALID)


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        challenge = self.path == "/auth" and not self.headers.get("Authorization")
        self.send_response(401 if challenge else 200)
        if challenge:
            self.send_header("WWW-Authenticate", 'Basic realm="test"')
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        if self.path == "/cookies":
            self.wfile.write(self.headers.get("Cookie", "absent").encode())
        else:
            self.wfile.write(self.headers.get("X-Test", "original").encode("latin-1"))

    def log_message(self, *args):
        pass


def check_network(call, context, evaluate, events, resume_fetch):
    scope = {"contexts": [context]}
    subscription = call("session.subscribe", {"events": ["network"], **scope})
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            url = "http://127.0.0.1:%s" % server.server_port
            call("browsingContext.navigate", {"context": context, "url": url + "/"})
            collector = call("network.addDataCollector", {"dataTypes":["response"],
                             "maxEncodedDataSize": 4096, **scope})
            call("network.setExtraHeaders", {"headers":[{"name":"X-Test","value":string("delivered")}], **scope})
            call("network.setCacheBehavior", {"cacheBehavior":"bypass", **scope})
            assert evaluate("fetch('/echo').then(r=>r.text())")["result"]["value"] == "delivered"
            call("network.setExtraHeaders", {"headers":[{"name":"X-Test","value":string("✓")}], **scope})
            assert evaluate("fetch('/echo').then(r=>r.text())")["result"]["value"] == "✓"
            call("network.setExtraHeaders", {"headers":[], **scope})
            call("network.setCacheBehavior", {"cacheBehavior":"default", **scope})
            for phase, command in [("beforeRequestSent","provideResponse"),
                                   ("beforeRequestSent","continueRequest"),
                                   ("responseStarted","continueResponse"),
                                   ("beforeRequestSent","failRequest"),
                                   ("authRequired","continueWithAuth")]:
                path = "/auth" if phase == "authRequired" else "/echo"
                intercept = call("network.addIntercept", {"phases":[phase], **scope,
                    "urlPatterns":[{"type":"string","pattern":url+path}]})
                events.clear()
                evaluate("window.done=fetch('" + path + "').then(async r=>[r.status,await r.text()]).catch(()=>null); void 0")
                blocked = [e["params"] for e in events if e["method"]=="network."+phase and e["params"]["isBlocked"]]
                assert len(blocked)==1 and blocked[0]["intercepts"]==[intercept["intercept"]], events
                request = {"request":blocked[0]["request"]["request"]}
                if phase=="beforeRequestSent":
                    call("network.continueResponse",request,INVALID)
                payload = {"provideResponse":{"body":string("replaced"), "statusCode":201},
                           "continueRequest":{"headers":[{"name":"X-Test","value":string("changed")}]},
                           "continueResponse":{"statusCode":202},
                           "continueWithAuth":{"action":"cancel"},
                           "failRequest":{}}[command]
                call("network."+command, {**request, **payload})
                call("network.failRequest", request, "no such request")
                result = evaluate("window.done")["result"]
                if command=="failRequest":
                    assert result["type"]=="null", result
                else:
                    code, content = [v["value"] for v in result["value"]]
                    if command=="provideResponse":
                        assert (code, content)==(201,"replaced")
                    if command=="continueRequest":
                        assert content=="changed"
                    if command=="continueResponse":
                        assert code==202
                    data = {**request, "dataType":"response", **collector}
                    assert call("network.getData",data)=={"bytes":string(content)}
                    call("network.disownData", data)
                    call("network.getData", data, "no such network data")
                call("network.removeIntercept", intercept)
                call("network.removeIntercept", intercept, "no such intercept")
            call("network.removeDataCollector",collector)
            rule = call("network.addIntercept", {"phases": ["authRequired"], **scope})
            events.clear()
            evaluate("window.authStatus=fetch('/auth').then(r=>r.status); void 0")
            challenge = next(e["params"] for e in events if e["method"]=="network.authRequired")
            assert challenge["response"]["authChallenges"] == [{"scheme":"basic","realm":"test"}]
            request = {"request": challenge["request"]["request"]}
            call("network.failRequest", request, INVALID)
            call("network.continueWithAuth", {**request, "action": "provideCredentials",
                 "credentials": {"type": "password", "username": "example", "password": "example"}})
            assert evaluate("window.authStatus")["result"]["value"] == 200
            call("network.continueWithAuth", {**request, "action": "cancel"}, "no such request")
            call("network.removeIntercept", rule)
            rule = call("network.addIntercept", {"phases": ["beforeRequestSent"], **scope})
            assert resume_fetch(context, "/echo", "provideResponse", {
                "body": string("async"), "cookies": [{"name": "one", "value": string("1")}]
            }) == "async"
            assert "one=1" in evaluate("document.cookie")["result"]["value"]
            for cookies, expected in [([], "absent"), ([{"name":"two","value":string("2")}], "two=2"),
                                      ([{"name":"one","value":string("3")}], "one=3")]:
                events.clear()
                assert resume_fetch(context, "/cookies", "continueRequest", {"cookies": cookies}) == expected
                before = next(e["params"]["request"] for e in events if e["method"]=="network.beforeRequestSent")
                after = next(e["params"]["request"] for e in events if e["method"]=="network.responseCompleted")
                assert before["request"] == after["request"]
                assert len(before["cookies"]) == 1 and before["cookies"][0]["value"] == string("1"), before
                assert after["cookies"] == (before["cookies"] if expected=="one=3" else [])
            assert resume_fetch(context, "/cookies", "continueRequest", {}) == "one=1"
            call("network.removeIntercept",rule)
            events.clear()
            assert evaluate("fetch('/cookies').then(r=>r.text())")["result"]["value"] == "one=1"
            request = next(e["params"]["request"] for e in events if e["method"]=="network.beforeRequestSent")
            assert request["cookies"] == before["cookies"], request
            events.clear()
            assert evaluate("fetch('/cookies',{credentials:'omit'}).then(r=>r.text())")["result"]["value"] == "absent"
            assert next(e["params"]["request"]["cookies"] for e in events
                        if e["method"]=="network.beforeRequestSent") == []
            rule = call("network.addIntercept", {"phases": ["responseStarted"], **scope})
            events.clear()
            navigation = call("browsingContext.navigate", {"context":context,"url":url+"/doc","wait":"none"})
            blocked = [e["params"] for e in events if e["method"]=="network.responseStarted"]
            assert len(blocked) == 1 and blocked[0]["isBlocked"]
            assert navigation["navigation"] == blocked[0]["navigation"]
            call("network.provideResponse", {"request":blocked[0]["request"]["request"],
                 "headers":[{"name":"Content-Type","value":string("text/html")}],
                 "body":string("<p>replacement</p>")})
            assert evaluate("document.querySelector('p').textContent")["result"]["value"] == "replacement"
            call("network.removeIntercept",rule)
        finally:
            server.shutdown()
            thread.join()
            call("session.unsubscribe",{"subscriptions":[subscription["subscription"]]})


def check_nodes_and_events(call, context, evaluate, events):
    target = {"context": context}
    url = "data:text/html,<div><button aria-label='Test'>Text</button><button>Text</button></div><input type=file>"
    call("browsingContext.navigate",dict(target,url=url))

    def locate(kind, value, **opts):
        return call("browsingContext.locateNodes", dict(target,locator={"type":kind,"value":value},**opts))["nodes"]

    div = locate("css","div")[0]
    buttons = locate("css","button")
    assert len(buttons)==2
    for kind, value in [("xpath", ".//button"), ("innerText","Text"), ("accessibility",{"role":"button"})]:
        assert locate(kind,value,startNodes=[div],maxNodeCount=1)==buttons[:1]
    assert locate("accessibility",{"name":"Test"})==buttons[:1]
    params = dict(target,locator={"type":"css","value":"div"})
    for bad in (0, False, 0.5, 2**53):
        call("browsingContext.locateNodes",dict(params,maxNodeCount=bad),INVALID)
    for bad in ([], [None], [{"sharedId":2}], {}):
        call("browsingContext.locateNodes",dict(params,startNodes=bad),INVALID)
    for kind, value in [("xpath",""), ("innerText",""), ("accessibility",{}), ("css","[")]:
        call("browsingContext.locateNodes",dict(target,locator={"type":kind,"value":value}),"invalid selector")
    file_input = locate("css","input")[0]
    call("input.setFiles", dict(target,element=file_input,files=[]))
    call("input.setFiles", dict(target,element=div,files=[]),"unable to set file input")
    call("input.setFiles", dict(target,element={"sharedId":"missing"},files=[]),"no such node")
    for bad in (False, [1], None):
        call("input.setFiles", dict(target,element=file_input,files=bad),INVALID)
    call("browsingContext.setViewport", {"context":"missing"}, "no such frame")
    call("browsingContext.handleUserPrompt",target,"no such alert")
    call("browsingContext.handleUserPrompt",dict(target,accept=1),INVALID)
    subscription=call("session.subscribe",{"events":["log","browsingContext.userPromptOpened",
        "browsingContext.userPromptClosed","browsingContext.fragmentNavigated"],"contexts":[context]})
    uuid.UUID(subscription["subscription"])
    events.clear()
    evaluate("console.warn('hello',2)")
    assert events[-1]["params"]["args"]==[string("hello"),{"type":"number","value":2}], events
    evaluate("alert('test')")
    call("browsingContext.getTree")
    assert sum(e["method"]=="browsingContext.userPromptOpened" for e in events) == 1
    call("browsingContext.handleUserPrompt",dict(target,accept=True))
    call("browsingContext.handleUserPrompt",target,"no such alert")
    assert any(e["method"]=="browsingContext.userPromptClosed" and e["params"]["accepted"] for e in events)
    call("browsingContext.navigate",dict(target,url=url+"#frag"))
    assert events[-1]["method"]=="browsingContext.fragmentNavigated"
    call("session.unsubscribe",{"subscriptions":[subscription["subscription"]]})
    call("browsingContext.startScreencast",dict(target,video={"frameRate":False}),INVALID)
    call("browsingContext.stopScreencast",{"screencast":"missing"},"no such screencast")
    call("webExtension.install",{"extensionData":{"type":"base64","value":"eA=="}},"invalid web extension")
    call("webExtension.install",{"extensionData":{"type":"path","path":1}},INVALID)
    call("webExtension.uninstall",{"extension":"unknown"},"no such web extension")
    call("browser.setDownloadBehavior",{"downloadBehavior":{"type":"allowed"}},INVALID)
    call("browser.setDownloadBehavior",{"downloadBehavior":{"type":"denied"}})
    call("browser.setDownloadBehavior",{"downloadBehavior":None})


def check_bluetooth(call, evaluate, resume, context):
    target = {"context": context}
    adapter = "bluetooth.simulateAdapter"
    for state in (None, True, "other", 1, {}, []):
        call(adapter, dict(target, state=state), INVALID)
    call(adapter, {"context":"unknown", "state":"powered-on"}, "no such frame")
    for state in ("absent", "powered-off", "powered-on"):
        call(adapter, dict(target, state=state))
        assert evaluate("navigator.bluetooth.getAvailability()")["result"]["value"] == (state != "absent")
    device = dict(target, address="09:09:09:09:09:09")
    peripheral = dict(device, name="Demo", manufacturerData=[{"key":17, "data":"AA=="}],
                      knownServiceUuids=[])
    add = "bluetooth.simulatePreconnectedPeripheral"
    for bad in (None, [1], [{"key":-1,"data":"AA=="}], [{"key":0,"data":1}]):
        call(add, dict(peripheral, manufacturerData=bad), INVALID)
    call(add, peripheral)
    service = dict(device, serviceUuid="0000180d-0000-1000-8000-00805f9b34fb")
    characteristic = dict(service, characteristicUuid="00002a21-0000-1000-8000-00805f9b34fb")
    descriptor = dict(characteristic, descriptorUuid="00002901-0000-1000-8000-00805f9b34fb")
    subscription = call("session.subscribe", {"events":["bluetooth"], "contexts":[context]})
    result = resume("navigator.bluetooth.requestDevice({filters:[{name:'Demo'}]}).then(d=>d.name)",
                    "requestDevicePromptUpdated", "handleRequestDevicePrompt",
                    lambda e:dict(target, prompt=e["prompt"], device=e["devices"][0]["id"], accept=True))
    assert result == string("Demo")
    result = resume("navigator.bluetooth.getDevices().then(([d])=>d.gatt.connect()).then(g=>g.connected)",
                    "gattConnectionAttempted", "simulateGattConnectionResponse",
                    lambda e:dict(device, code=0))
    assert result == {"type":"boolean", "value":True}
    for method, payload in (("simulateService", dict(device, uuid=service["serviceUuid"])),
                            ("simulateCharacteristic", dict(characteristic, characteristicProperties={"read":True})),
                            ("simulateDescriptor", descriptor)):
        call("bluetooth."+method, dict(payload,type="add"))
        call("bluetooth."+method, dict(payload,type="add"), INVALID)
    call("bluetooth.simulateCharacteristic", dict(characteristic, type="remove",
         characteristicProperties={"read":True}), INVALID)
    call("bluetooth.simulateDescriptorResponse", dict(descriptor,type="read",code=0), INVALID)
    expression = ("navigator.bluetooth.getDevices().then(([d])=>d.gatt.getPrimaryService('"
                  +service["serviceUuid"]+"')).then(s=>s.getCharacteristic('"
                  +characteristic["characteristicUuid"]+"'))")
    result = resume(expression+".then(c=>c.readValue()).then(v=>v.getUint8(0))",
                    "characteristicEventGenerated", "simulateCharacteristicResponse",
                    lambda e:dict(characteristic, type="read", code=0, data=[23]))
    assert result["value"] == 23

    def respond_write(event):
        assert event["type"] == "write-with-response" and event["data"] == [1, 2]
        return dict(characteristic, type="write", code=0)

    resume(expression+".then(c=>c.writeValueWithResponse(new Uint8Array([1,2])))",
           "characteristicEventGenerated", "simulateCharacteristicResponse", respond_write)
    result = resume(expression+".then(c=>c.getDescriptor('"+descriptor["descriptorUuid"]+
                    "')).then(d=>d.readValue()).then(v=>v.getUint8(0))",
                    "descriptorEventGenerated", "simulateDescriptorResponse",
                    lambda e:dict(descriptor, type="read", code=0, data=[42]))
    assert result["value"] == 42
    call("bluetooth.simulateGattDisconnection", device)
    assert not evaluate("navigator.bluetooth.getDevices().then(([d])=>d.gatt.connected)")["result"]["value"]
    call("bluetooth.disableSimulation", target)
    call(add, peripheral, "unknown error")
    call("session.unsubscribe", {"subscriptions":[subscription["subscription"]]})


def check_classic_upgrade(port):
    """BiDi targets and the current Classic window are independent."""
    client = http.client.HTTPConnection("127.0.0.1", port, timeout=8)
    root = "/session"

    def classic(method, path, body=None):
        client.request(method, root + path, json.dumps(body) if body is not None else None,
                       {"Content-Type":"application/json"})
        reply = client.getresponse()
        value = json.loads(reply.read())["value"]
        assert reply.status == 200, (path, value)
        return value

    caps = {"webSocketUrl": True, "unhandledPromptBehavior": "ignore"}
    session = classic("POST", "", {"capabilities":{"alwaysMatch":caps}})
    root += "/" + session["sessionId"]
    ws = websocket.create_connection(session["capabilities"]["webSocketUrl"], timeout=8, suppress_origin=True)
    events = []
    seq = 0

    def bidi(method, **params):
        nonlocal seq
        seq += 1
        ws.send(json.dumps({"id":seq, "method":method, "params":params}))
        while True:
            message = json.loads(ws.recv())
            if message["type"] == "event":
                events.append(message)
                continue
            assert message["id"] == seq and message["type"] == "success", message
            return message["result"]

    try:
        first = classic("GET", "/window")
        classic("POST", "/url", {"url":"data:text/html,<iframe srcdoc='child'></iframe>"})
        classic("POST", "/frame", {"id":0})
        second = bidi("browsingContext.create", type="tab")["context"]
        bidi("browsingContext.navigate", context=second, url="data:text/html,second")
        assert classic("GET", "/window") == first
        assert classic("POST", "/execute/sync", {"script":"return document.body.innerText","args":[]}) == "child"
        classic("POST", "/frame", {"id":None})
        bidi("session.subscribe", events=["browsingContext.userPromptOpened","browsingContext.userPromptClosed"])
        bidi("script.evaluate", target={"context":first}, expression="prompt('name')", awaitPromise=False)
        assert classic("GET", "/alert/text") == "name"
        classic("POST", "/alert/text", {"text":"  hello  "})
        bidi("browsingContext.handleUserPrompt", context=first, accept=True)
        closed = next(e["params"] for e in events if e["method"]=="browsingContext.userPromptClosed")
        assert closed["userText"] == "  hello  " and closed["accepted"], closed
    finally:
        ws.close()
        classic("DELETE", "")
        client.close()


def check(binary):
    with subprocess.Popen([binary,"serve","--webdriver","--allow-private-networks","--port=0","--max-sessions=1"],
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

            def resume_bluetooth(expression, event, command, response):
                nonlocal seq
                seq += 2
                params = {"target":target, "expression":expression, "awaitPromise":True, "userActivation":True}
                ws.send(json.dumps({"id":seq-1, "method":"script.evaluate", "params":params}))
                replies = {}
                while len(replies) < 2:
                    msg = json.loads(ws.recv())
                    if msg["type"] == "event":
                        if msg["method"] == "bluetooth."+event:
                            assert msg["params"]["context"] == second
                            ws.send(json.dumps({"id":seq, "method":"bluetooth."+command,
                                                "params":response(msg["params"])}))
                    else:
                        assert msg["type"] == "success", msg
                        replies[msg["id"]] = msg["result"]
                assert replies[seq-1]["type"] == "success", replies
                return replies[seq-1]["result"]

            def resume_fetch(context, path, command, changes):
                """Resume a paused request while its script command is still outstanding."""
                nonlocal seq
                seq += 2
                pending = seq - 1
                params = {"target": {"context": context}, "awaitPromise": True,
                          "expression": "fetch(" + json.dumps(path) + ").then(r => r.text())"}
                ws.send(json.dumps({"id": pending, "method": "script.evaluate", "params": params}))
                replies = {}
                resumed = False
                while len(replies) < 2:
                    msg = json.loads(ws.recv())
                    if msg["type"] == "event":
                        events.append(msg)
                        if msg["method"] == "network.beforeRequestSent" and msg["params"]["isBlocked"]:
                            assert not resumed
                            resumed = True
                            request = msg["params"]["request"]["request"]
                            ws.send(json.dumps({"id": seq, "method": "network." + command,
                                                "params": {"request": request, **changes}}))
                        continue
                    assert resumed and msg["type"] == "success", msg
                    assert msg["id"] in (pending, seq) and msg["id"] not in replies, msg
                    replies[msg["id"]] = msg["result"]
                assert replies[seq] == {}
                return replies[pending]["result"]["value"]

            assert call("session.status")["ready"]
            call("browsingContext.getTree",error="invalid session id")
            # Keep alerts open for the explicit handleUserPrompt check.
            caps={"capabilities":{"alwaysMatch":{"browserName":"crowser","unhandledPromptBehavior":{"alert":"ignore"}}}}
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
            realms = call("session.subscribe", {"contexts":[second],
                          "events":["script.realmCreated","script.realmDestroyed"]})
            assert any(e["method"] == "script.realmCreated" and
                       e["params"]["realm"] == isolated["realm"] and
                       e["params"]["sandbox"] == "isolated" for e in events)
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
            assert any(e["method"] == "script.realmDestroyed" and
                       e["params"]["realm"] == isolated["realm"] for e in events)
            call("session.unsubscribe", {"subscriptions":[realms["subscription"]]})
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
            # The same realm must keep using native accessors and collection methods.
            data=evaluate("""(() => {
                const p=document.querySelector('p');
                p.id='example';
                const a=p.attributes[0], items=new Map([['id',a]]);
                const trap=()=>{seen[seen.length]='override';throw Error('page override')};
                Array.prototype.push=WeakMap.prototype.get=String.prototype.slice=trap;
                Object.getPrototypeOf(items.entries()).next=trap;
                d(Node.prototype,'nodeType',{get:trap});
                d(Attr.prototype,'nodeValue',{get:trap});
                d(RegExp.prototype,'global',{get:trap});
                return [p,items,a,/ok/gi];
            })()""")["result"]["value"]
            assert data[0]["value"]["attributes"]=={"id":"example"}
            attr=data[1]["value"][0][1]
            assert attr["type"]=="node" and attr["value"]["nodeType"]==2
            assert attr["value"]["nodeValue"]=="example" and attr["sharedId"]==data[2]["sharedId"]
            assert data[3]=={"type":"regexp","value":{"pattern":"ok","flags":"gi"}}
            assert evaluate("seen.length")["result"]["value"]==0
            call("browsingContext.navigate",dict(target,url="data:text/html,<iframe srcdoc='child'></iframe>"))
            sub=call("browsingContext.getTree",dict(root=second))["contexts"][0]["children"][0]["context"]
            child_shot = call("browsingContext.captureScreenshot", {"context":sub})
            assert dimensions(child_shot) == (300,150), dimensions(child_shot)
            assert evaluate("frames[0]")["result"]=={"type":"window","value":{"context":sub}}
            nested=evaluate("(()=>{let a=[];for(let i=1;i<100;++i)a=[a];return a})()")["result"]
            for _ in range(99):
                nested=nested["value"][0]
            assert nested=={"type":"array","value":[]}
            assert all(realm["userContext"] == group for realm in
                       call("script.getRealms", target)["realms"])
            assert any(e["method"]=="script.message" and e["params"]["source"]["userContext"]==group
                       for e in events)
            call("browsingContext.traverseHistory", dict(target, delta=0))
            call("browsingContext.traverseHistory", dict(target, delta=0.5), INVALID)
            date_args = {"target":target, "functionDeclaration":"d=>d instanceof Date && Number.isNaN(d.getTime())",
                         "awaitPromise":False}
            for value in ("-000000-01-01", "2024-01-01T00:00+24:00", "2024-01-01T24:30Z", "2024-13-01"):
                call("script.callFunction", dict(date_args,arguments=[{"type":"date","value":value}]), INVALID)
            for value in ("+275760-09-13T00:00:00.001Z", "-271821-04-19T23:59:59.999Z",
                          "+275760-09-13T00:00:00.000-01:00", "-271821-04-20T00:00:00.000+01:00"):
                assert call("script.callFunction", dict(date_args,arguments=[
                    {"type":"date","value":value}]))["result"]["value"] is True, value
            window = tree["clientWindow"]
            size = call("browser.setClientWindowState", {"clientWindow":window, "state":"normal",
                        "x":-5.0, "width":780.0})
            assert size["x"] == -5 and size["width"] == 780
            background = call("browsingContext.create", {"type":"tab", "referenceContext":second,
                              "background":True, "userContext":group})["context"]
            def focused(context):
                return call("script.evaluate", {"target":{"context":context},
                            "expression":"document.hasFocus()", "awaitPromise":False})["result"]["value"]
            assert not focused(background) and focused(second)
            call("browsingContext.activate", {"context":background})
            assert focused(background) and not focused(second)
            call("browsingContext.close", {"context":background})
            call("browsingContext.activate", target)
            assert focused(second)
            history = call("session.subscribe", {"events":["browsingContext.historyUpdated",
                           "browsingContext.fragmentNavigated"], "contexts":[second]})
            events.clear()
            result = evaluate("history.pushState(null,'',location.href+'#a');history.replaceState({},'')")
            assert result["type"] == "success", result
            updates = [e["params"] for e in events if e["method"] == "browsingContext.historyUpdated"]
            assert len(updates)==2 and all("navigation" not in e for e in updates), events
            call("session.unsubscribe", {"subscriptions":[history["subscription"]]})
            check_bluetooth(call, evaluate, resume_bluetooth, second)
            check_storage(call, second, group)
            check_emulation(call, second, evaluate)
            check_nodes_and_events(call, second, evaluate, events)
            check_network_errors(call)
            check_network(call, second, evaluate, events, resume_fetch)
            call("browser.removeUserContext",{"userContext":group})
            call("browsingContext.getTree",{"root":second},error="no such frame")
            call("browser.removeUserContext",{"userContext":group},error="no such user context")
            call("session.unsubscribe",{"subscriptions":[subscription]})
            call("session.end")
            ws.close()
            check_classic_upgrade(port)
            print("BiDi user contexts, subscriptions, typed values, handles, nodes and sandbox passed")
        finally:
            server.terminate()


if __name__=="__main__":
    check(str(Path(sys.argv[1]).resolve(strict=True)))
