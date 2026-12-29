"""Check the browser's own product and version in both WebDriver handshakes."""
import json
import re
import subprocess
import sys
from urllib.request import Request, urlopen

import websocket


def check(binary):
    name, version = subprocess.check_output([binary, "version"], text=True).strip().split()
    assert name == "crowser"
    with subprocess.Popen([binary, "serve", "--webdriver", "--port", "0"],
                          stderr=subprocess.PIPE, text=True) as server:
        try:
            root = re.search(r"http://127\.0\.0\.1:\d+", server.stderr.readline())[0]
            payload = {"capabilities": {"alwaysMatch": {"browserName": name}}}
            with urlopen(Request(root + "/session", data=json.dumps(payload).encode(),
                                 headers={"Content-Type": "application/json"}), timeout=10) as r:
                session = json.load(r)["value"]
                classic = session["capabilities"]
            with urlopen(Request(root + "/session/" + session["sessionId"], method="DELETE"), timeout=10):
                pass
            ws = websocket.create_connection(root.replace("http:", "ws:") + "/session",
                                             timeout=10, suppress_origin=True)
            try:
                ws.send(json.dumps({"id": 1, "method": "session.new", "params": payload}))
                bidi = json.loads(ws.recv())["result"]["capabilities"]
            finally:
                ws.close()
            for details in (classic, bidi):
                assert (details["browserName"], details["browserVersion"]) == (name, version), details
            print(name, version, "matches WebDriver Classic and BiDi")
        finally:
            server.terminate()


if __name__ == "__main__":
    check(sys.argv[1])
