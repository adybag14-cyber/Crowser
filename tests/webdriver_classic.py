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
            assert command("DELETE", root+"/window") == []
            command("GET", root+"/window/handles", None, 404, "invalid session id")
            assert command("GET", "/status")["ready"]
            print("WebDriver Classic headers, capabilities, timeouts, windows and cleanup passed")
            client.close()
        finally:
            server.terminate()


if __name__ == "__main__":
    check(str(Path(sys.argv[1]).resolve(strict=True)))
