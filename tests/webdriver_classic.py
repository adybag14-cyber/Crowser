"""Check the WebDriver Classic wire format and a full window/session lifecycle."""
import base64
import http.client
from http.server import BaseHTTPRequestHandler, HTTPServer
import struct
from threading import Thread
from urllib.parse import quote
import json
from pathlib import Path
import re
import subprocess
import sys


def check_authenticators(command, root):
    endpoint = root + "/webauthn/authenticator"
    config = {"protocol": "ctap2", "transport": "internal", "hasResidentKey": True}

    def invalid(path, body):
        command("POST", path, body, 400, "invalid argument")

    for field in ("protocol", "transport", "hasResidentKey", "isUserConsenting",
                  "hasUserVerification", "isUserVerified", "defaultBackupState"):
        for value in (None, 1, {}, [], "invalid"):
            invalid(endpoint, {**config, field: value})
    for protocol in ("ctap1/u2f", "ctap2", "ctap2_1"):
        for transport in ("internal", "ble", "nfc", "hybrid", "usb", "smart-card"):
            auth = command("POST", endpoint, dict(protocol=protocol, transport=transport))
            assert isinstance(auth, str)
            command("DELETE", endpoint + "/" + auth)
    auth = endpoint + "/" + command("POST", endpoint, config)
    other = endpoint + "/" + command("POST", endpoint, dict(config, hasResidentKey=False))
    add = auth + "/credential"
    entries = auth + "/credentials"
    key = "Y3JlZC0x"
    props = entries + "/" + key + "/props"
    credential = dict(credentialId=key, isResidentCredential=True, userHandle="dXNlcg",
                      privateKey="AQID", rpId="example.org", signCount=None, largeBlob="YWJj")
    invalid(other + "/credential", credential)
    for field in ("credentialId", "isResidentCredential", "userHandle", "privateKey", "rpId", "signCount"):
        invalid(add, {k: v for k, v in credential.items() if k != field})
        for value in ([], {}, 1.2):
            invalid(add, {**credential, field: value})
    for field in ("credentialId", "privateKey", "userHandle", "largeBlob"):
        invalid(add, {**credential, field: "!!"})
    assert command("GET", entries) == []
    assert command("POST", add, credential) is None
    assert command("GET", other + "/credentials") == []
    for value in (True, False):
        assert command("POST", auth + "/uv", {"isUserVerified": value}) is None
    invalid(auth + "/uv", {"isUserVerified": 1})
    for count in (0, 42, 2**32 - 1, None):
        updates = {"backupEligibility": True, "backupState": True, "signCount": count}
        command("POST", props, updates)
        for bad in (True, -1, 2**32, 0.5, "0"):
            invalid(props, {"signCount": bad, "backupState": False})
        for field in ("backupState", "backupEligibility"):
            invalid(props, {field: None})
        saved, = command("GET", entries)
        assert all(saved[k] == v for k, v in {**credential, **updates}.items())
    command("POST", add, dict(credential, credentialId="YQ"))
    command("DELETE", entries + "/" + key)
    command("DELETE", entries + "/" + key, None, 400, "invalid argument")
    invalid(props, {})
    assert len(command("GET", entries)) == 1
    command("DELETE", entries)
    assert command("GET", entries) == []
    for path in (auth, other):
        command("DELETE", path)
        command("GET", path + "/credentials", None, 400, "invalid argument")
        command("DELETE", path, None, 400, "invalid argument")


def check_cookies(command, root):
    endpoint = root + "/cookie"
    basic = {"name": "hello", "value": "world"}
    for url in ("about:blank", "data:text/html,foo"):
        command("POST", root + "/url", {"url": url})
        command("POST", endpoint, {"cookie": basic}, 400, "invalid cookie domain")
        command("GET", endpoint + "/hello", None, 404, "no such cookie")

    class Page(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(b"<!doctype html><body>cookies</body>")

        def log_message(self, *args):
            pass

    with HTTPServer(("127.0.0.1", 0), Page) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            base = f"http://127.0.0.1:{server.server_port}"
            command("POST", root + "/url", {"url": base + "/common/blank"})
            descriptor = {"name":"geolocation"}
            command("POST", root+"/permissions", {"descriptor":descriptor,"state":"unknown"},400,"invalid argument")
            for state in ("granted","denied","prompt"):
                command("POST", root+"/permissions", {"descriptor":descriptor,"state":state})
                assert command("POST", root+"/execute/async", {"script":
                    "const done=arguments[0]; navigator.permissions.query({name:'geolocation'}).then(r=>done(r.state))",
                    "args":[]}) == state
            for field in ("name", "value", "domain", "path", "httpOnly", "secure", "expiry", "sameSite"):
                for bad in (None, [], {}, 1.5):
                    command("POST", endpoint, {"cookie": {**basic, field: bad}}, 400, "invalid argument")
            for bad in (True, -1, 2**53):
                command("POST", endpoint, {"cookie": dict(basic, expiry=bad)}, 400, "invalid argument")
            command("POST", endpoint, {"cookie": dict(basic, sameSite="strict")}, 400, "invalid argument")
            command("POST", endpoint, {"cookie": dict(basic, domain="example.org")}, 400, "invalid cookie domain")
            command("POST", endpoint, {"cookie": dict(basic, name="bad;name")}, 500, "unable to set cookie")
            command("POST", endpoint, {"cookie": dict(basic, path="/private")})
            for site in ("Strict", "Lax", "None"):
                command("POST", endpoint, {"cookie": dict(basic, httpOnly=True, sameSite=site)})
                saved = command("GET", endpoint + "/hello")
                assert saved["sameSite"] == site and saved["httpOnly"] and "expiry" not in saved
            command("POST", endpoint, {"cookie": dict(basic, name="another")})
            command("DELETE", endpoint + "/hello")
            assert [c["name"] for c in command("GET", endpoint)] == ["another"]
            command("DELETE", endpoint)
            command("POST", root + "/url", {"url": base + "/private/test"})
            assert command("GET", endpoint + "/hello")["path"] == "/private"
            command("POST", endpoint, {"cookie": dict(basic, path="/private", expiry=0)})
            assert command("GET", endpoint) == []
        finally:
            server.shutdown()


def check_windows(command, root):
    rect = root + "/window/rect"
    old = command("GET", rect)
    for key in ("x", "y", "width", "height"):
        for bad in ("1", [], {}, True, False, 2**31, -2**31 - 1):
            command("POST", rect, {key: bad}, 400, "invalid argument")
    command("POST", rect, {"width": 300, "height": -1}, 400, "invalid argument")
    assert command("POST", rect, {"width": None}) == old
    assert command("POST", rect, {"x": -9.5, "height": 451.9}) == dict(old, x=-9, height=451)
    for mode in ("maximize", "fullscreen", "minimize"):
        result = command("POST", root + "/window/" + mode, {})
        assert result == command("GET", rect)
        assert result == command("POST", root + "/window/" + mode, {})
    assert command("POST", rect, old) == old
    assert command("POST", root + "/privacy", {"gpc": True}) == {"gpc": True}
    assert command("GET", root + "/privacy") == {"gpc": True}
    command("POST", root + "/privacy", {"gpc": 0}, 400, "invalid argument")


def check(binary):
    with subprocess.Popen([binary, "serve", "--webdriver", "--allow-private-networks", "--allow-local-files", "--max-sessions=1", "--port=0"],
                          stderr=subprocess.PIPE, text=True) as server:
        try:
            port = re.search(r"http://127\.0\.0\.1:(\d+)", server.stderr.readline())[1]
            client = http.client.HTTPConnection("127.0.0.1", int(port), timeout=15)

            def command(method, path, data=None, status=200, error=None):
                body = None if method != "POST" else json.dumps(data)
                client.request(method, path, body, {"Content-Type": "application/json"})
                response = client.getresponse()
                value = json.loads(response.read())["value"]
                assert response.status == status, (path, response.status, value)
                assert response.getheader("Content-Type") == "application/json; charset=utf-8"
                assert response.getheader("Cache-Control") == "no-cache"
                if error is not None:
                    assert value["error"] == error, value
                    assert set(value) >= {"message", "stacktrace"}
                return value

            assert command("GET", "/status")["ready"]
            for invalid in ({}, None, {"capabilities": {"firstMatch": []}},
                            {"capabilities": {"alwaysMatch": {"timeouts": {"script": 0.5}}}}):
                command("POST", "/session", invalid, 400, "invalid argument")
            command("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "unavailable"}}},
                    500, "session not created")
            session = command("POST", "/session", {"capabilities": {"firstMatch": [
                {"browserName": "unavailable"}, {"browserName": "crowser", "timeouts": {"script": None}}]}})
            assert session["capabilities"]["browserName"] == "crowser"
            assert not command("GET", "/status")["ready"]
            command("POST", "/session", {"capabilities": {}}, 500, "session not created")
            root = "/session/" + session["sessionId"]
            assert command("GET", root+"/timeouts") == {"implicit": 0, "pageLoad": 300000, "script": None}
            command("POST", root+"/timeouts", {"implicit": 7, "pageLoad": 0, "script": False}, 400,
                    "invalid argument")
            assert command("GET", root+"/timeouts")["implicit"] == 0
            command("POST", root+"/timeouts", {"implicit": None, "pageLoad": 30000, "script": 1500})
            assert command("GET", root+"/timeouts")["implicit"] is None
            command("POST", root+"/frame", {"id": -1}, 400, "invalid argument")
            first = command("GET", root+"/window")
            second = command("POST", root+"/window/new", {"type": "tab"})["handle"]
            assert command("GET", root+"/window") == first
            command("POST", root+"/window", {"handle": second})
            assert command("DELETE", root+"/window") == [first]
            command("GET", root+"/title", None, 404, "no such window")
            command("POST", root+"/window", {"handle": second}, 404, "no such window")
            command("POST", root+"/window", {"handle": first})
            assert command("GET", root+"/title") == ""
            command("GET", root+"/alert/text", None, 404, "no such alert")
            command("POST", root+"/url", {"url": "data:text/html,"
                    "<fieldset disabled><legend><input id=a value=hello></legend>"
                    "<input id=b></fieldset><textarea readonly></textarea>"
                    "<button disabled></button><input type=number value=42 id=n>"
                    "<select disabled><optgroup><option>one</option></optgroup></select>"
                    "<div style='display:none'>hidden</div><p contenteditable>text</p>"})

            def element(selector):
                result = command("POST", root+"/element", {"using":"css selector", "value":selector})
                return root+"/element/"+result["element-6066-11e4-a52e-4f735466cecf"]

            for selector in ("fieldset", "#b", "button", "select", "optgroup", "option"):
                assert command("GET", element(selector)+"/enabled") is False, selector
            for selector in ("#b", "button", "textarea"):
                command("POST", element(selector)+"/clear", {}, 400, "invalid element state")
            for selector in ("#a", "#n"):
                field = element(selector)
                assert command("GET", field+"/enabled") is True
                assert command("POST", field+"/clear", {}) is None
                assert command("GET", field+"/property/value") == ""
            command("POST", element("div")+"/click", {}, 400, "element not interactable")
            command("POST", element("p")+"/clear", {})
            assert command("GET", element("p")+"/property/textContent") == ""

            input_types = (
                "button checkbox color date datetime datetime-local email file hidden image month "
                "number password radio range reset search submit tel text time url week"
            ).split()
            non_editable = "button checkbox hidden image radio reset submit".split()
            for attribute, types in (("disabled", input_types), ("readonly", input_types),
                                     ("", non_editable)):
                controls = [f'<input type="{t}" id="input-{t}" {attribute}>' for t in types]
                controls.extend(f'<button type="{t}" id="button-{t}" {attribute}></button>'
                                for t in ("button", "reset", "submit"))
                command("POST", root+"/url", {"url": "data:text/html,"+"".join(controls)})
                for selector in (["#input-"+t for t in types] +
                                 ["#button-button", "#button-reset", "#button-submit"]):
                    handle = element(selector)
                    assert command("GET", handle+"/enabled") is (attribute != "disabled"), selector
                    command("POST", handle+"/clear", {}, 400, "invalid element state")
            command("POST", root+"/url", {"url": "data:text/html,"
                    "<fieldset disabled><legend>first</legend><legend><input></legend></fieldset>"
                    "<textarea disabled></textarea><select disabled><optgroup><option>item</option>"
                    "</optgroup></select>"})
            for tag in ("input", "textarea", "select", "option", "optgroup"):
                handle = element(tag)
                assert command("GET", handle+"/enabled") is False, tag
                command("POST", handle+"/clear", {}, 400, "invalid element state")
            check_authenticators(command, root)
            check_windows(command, root)
            check_cookies(command, root)
            markup = """<!doctype html><input checked=false readonly><input type=color value="#ff0000">
                <button hidden>go</button><input type=file><p itemscope>hello</p>
                <textarea>hi</textarea><div style="width:0;height:10px"></div>
                <select multiple><option>a</option><option>b</option></select>
                <iframe srcdoc="<p>child</p>"></iframe>"""
            command("POST", root+"/url", {"url": "data:text/html,"+quote(markup)})
            for selector, attr in (("input", "checked"), ("input", "READONLY"), ("button", "hidden"),
                                   ("p", "itemscope"), ("select", "multiple")):
                assert command("GET", element(selector)+"/attribute/"+attr) == "true"
            assert command("GET", element("p")+"/attribute/hidden") is None
            assert command("GET", element("input[type=color]")+"/attribute/value") == "#ff0000"
            command("POST", element("input[type=color]")+"/clear", {})
            assert command("GET", element("input[type=color]")+"/property/value") == "#000000"
            execute = lambda script: command("POST", root+"/execute/sync", {"script": script, "args": []})
            assert command("GET", root+"/source") == execute("return document.documentElement.outerHTML")
            for xpath in ("(", "count(//input)", "//input/@type"):
                command("POST", root+"/element", {"using":"xpath","value":xpath}, 400, "invalid selector")
            assert len(command("POST", root+"/elements", {"using":"tag name","value":"INPUT"})) == 3
            execute("window.events=[];for(const e of ['focus','change','blur'])"
                    "document.querySelector('textarea').addEventListener(e,()=>events.push(e));")
            for _ in range(2):
                command("POST", element("textarea")+"/clear", {})
                assert execute("return events") == ["focus", "change", "blur"]
            command("POST", element("p")+"/value", {"text":"a"}, 400, "element not interactable")
            option = element("option")
            for selected in (True, False):
                command("POST", option+"/click", {})
                assert command("GET", option+"/selected") is selected
            file = element("input[type=file]")
            execute("window.events=[];for(const e of ['focus','input','change'])"
                    "document.querySelector('[type=file]').addEventListener(e,()=>events.push(e))")
            command("POST", file+"/click", {}, 400, "invalid argument")
            command("POST", file+"/value", {"text":""}, 400, "invalid argument")
            command("POST", file+"/value", {"text":str(Path(__file__).resolve())})
            assert execute("return events") == ["input","change"]
            assert execute("return document.querySelector('[type=file]').files.length") == 1
            execute("document.querySelector('[type=file]').multiple=true")
            command("POST", file+"/value", {"text":str(Path(__file__).resolve())})
            assert execute("return document.querySelector('[type=file]').files.length") == 2
            command("POST", file+"/clear", {})
            assert execute("return document.querySelector('[type=file]').files.length") == 0
            command("GET", element("div")+"/screenshot", None, 500, "unable to capture screen")
            shot = base64.b64decode(command("GET", element("p")+"/screenshot"), validate=True)
            assert all(struct.unpack(">II", shot[16:24]))
            command("POST", root+"/frame", {"id": 0})
            assert command("GET", element("p")+"/text") == "child"
            command("POST", root+"/frame/parent", {})
            assert command("GET", element("p")+"/text") == "hello"
            command("POST", element("html")+"/value", {"text":"a"})
            assert execute("return document.activeElement===document.documentElement")
            assert execute("return document.documentElement.hasAttribute('tabindex')") is False
            command("POST", element("iframe")+"/value", {"text":"a"})
            assert execute("return document.activeElement.tagName") == "IFRAME"
            execute("window.onmessage = () => document.querySelector('iframe').remove()")
            command("POST", root+"/frame", {"id": 0})
            execute("parent.postMessage('close', '*')")
            command("GET", root+"/source", None, 404, "no such window")
            command("POST", root+"/frame", {"id": None})
            assert command("GET", element("p")+"/text") == "hello"
            assert command("DELETE", root+"/window") == []
            command("GET", root+"/window/handles", None, 404, "invalid session id")
            assert command("GET", "/status")["ready"]
            print("WebDriver Classic headers, capabilities, timeouts, windows and cleanup passed")
            client.close()
        finally:
            server.terminate()


if __name__ == "__main__":
    check(str(Path(sys.argv[1]).resolve(strict=True)))
