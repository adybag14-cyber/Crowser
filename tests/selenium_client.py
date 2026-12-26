"""Selenium and BiDi checks with a local document and no driver executable."""
import json
import re
import subprocess
import sys
from urllib.parse import quote

import websocket
from selenium import webdriver
from selenium.webdriver.common.by import By


def main(binary):
    with subprocess.Popen([binary, "serve", "--webdriver", "--port", "0"],
                          stderr=subprocess.PIPE, text=True) as server:
        try:
            address = re.search(r"http://\S+", server.stderr.readline()).group()
            opts = webdriver.ChromeOptions()
            opts.set_capability("webSocketUrl", True)
            with webdriver.Remote(command_executor=address, options=opts) as page:
                doc = """<title>Menu</title><h1>Ready</h1><input id=name>
                <button onclick="document.querySelector('h1').textContent=document.querySelector('input').value">Submit</button>
                <ul><li>Tea</li><li>Coffee</li></ul>"""
                page.get("data:text/html," + quote(doc))
                assert page.title == "Menu"
                assert [e.text for e in page.find_elements(By.CSS_SELECTOR, "li")] == ["Tea", "Coffee"]
                page.find_element(By.ID, "name").send_keys("Ada")
                page.find_element(By.TAG_NAME, "button").click()
                assert page.find_element(By.XPATH, "//h1").text == "Ada"
                assert page.execute_script("return document.title") == "Menu"
                assert page.get_screenshot_as_png()[1:4] == b"PNG"
                assert page.print_page().startswith("JVBER")
                print("Selenium navigation, selectors, form, JS, screenshot and print passed")
                ws = websocket.create_connection(page.capabilities["webSocketUrl"], timeout=8, suppress_origin=True)
                try:
                    def call(method, params):
                        ws.send(json.dumps(dict(id=1,method=method,params=params)))
                        return json.loads(ws.recv())["result"]
                    ctx = call("browsingContext.getTree", {})["contexts"][0]["context"]
                    result = call("script.evaluate", dict(target={"context":ctx},expression="document.querySelector('h1').textContent",awaitPromise=True))
                    assert result["result"]["value"] == "Ada", result
                    print("BiDi shared session passed")
                finally:
                    ws.close()
        finally:
            server.terminate()


if __name__ == "__main__":
    main(sys.argv[1])
