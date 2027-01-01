"""Check the WebDriver Classic wire format and a full window/session lifecycle."""
import http.client
import json
from pathlib import Path
import re
import subprocess
import sys


def check(binary):
    with subprocess.Popen([binary, "serve", "--webdriver", "--max-sessions=1", "--port=0"],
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
            assert command("DELETE", root+"/window") == []
            command("GET", root+"/window/handles", None, 404, "invalid session id")
            assert command("GET", "/status")["ready"]
            print("WebDriver Classic headers, capabilities, timeouts, windows and cleanup passed")
            client.close()
        finally:
            server.terminate()


if __name__ == "__main__":
    check(str(Path(sys.argv[1]).resolve(strict=True)))
