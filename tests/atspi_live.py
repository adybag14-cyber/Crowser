"""Exercise the browser through an AT-SPI client and WebDriver.

Run in an isolated Linux desktop with a private bus and the AT-SPI typelib.
Pass the Crowser executable as the first argument. Include "live" for edits.
"""

import json
import socket
import subprocess
import sys
import time
import urllib.parse
import urllib.request
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402


def wait_for(check):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        while GLib.MainContext.default().pending():
            GLib.MainContext.default().iteration(False)
        try:
            value = check()
            if value:
                return value
        except (OSError, GLib.Error):
            pass
        time.sleep(0.04)
    raise AssertionError("Timed out in " + check.__name__)


def children(obj):
    return [obj.get_child_at_index(i) for i in range(obj.get_child_count())]


def controls():
    found = {}
    for app in children(desktop):
        if not app or app.get_name() != "Crowser" or app.get_process_id() != server.pid:
            continue
        work = children(app)
        while work:
            node = work.pop()
            if not node:
                continue
            k = node.get_attributes().get("id", "")
            if k:
                found[k] = node
            work.extend(children(node))
    if {"graphic", "choices", "text", "fixed", "private"} <= found.keys():
        return found


def req(path, data=None):
    body = json.dumps(data).encode() if data is not None else None
    request = urllib.request.Request(
        addr + path, body, {"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(request, timeout=7) as f:
        return json.loads(f.read())["value"]


def inspect(script):
    return req(base + "/execute/sync", {"script": "return " + script, "args": []})


def events():
    return inspect("Array.from(window.changes)")


def content():
    return inspect("document.getElementById('text').value")


def selection():
    return inspect(
        "Array.from(document.getElementById('choices').selectedOptions,o=>o.value)"
    )


desktop = Atspi.get_desktop(0)
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
addr = "http://127.0.0.1:" + str(port)
server = subprocess.Popen(
    [sys.argv[1], "serve", "--webdriver", "--port", str(port), "--max-sessions", "1"]
)
try:
    wait_for(lambda: req("/status"))
    session = req("/session", {"capabilities": {"alwaysMatch": {}}})
    base = "/session/" + session["sessionId"]
    doc = """<!doctype html><title>Active controls</title><style>body{margin:0}#graphic{position:absolute;top:120px;left:50px;width:70px;height:32px}</style>
    <div role="img" aria-label="Diagram" id="graphic"></div>
    <input id="text" value="X"><input id="fixed" readonly value="Read only">
    <input id="private" type="password"><select multiple size="3" id="choices">
    <option value="a">A</option><option value="b" selected>B</option><option value="c">C</option></select>
    <script>window.changes=[];for(const el of document.querySelectorAll('input,select'))el.addEventListener('change',()=>changes.push(el.id))</script>"""
    req(
        base + "/url",
        {"url": "data:text/html;charset=utf-8," + urllib.parse.quote(doc)},
    )
    ui = wait_for(controls)
    img = Atspi.Accessible.get_image_iface(ui["graphic"])
    size = Atspi.Image.get_image_size(img)
    pos = Atspi.Image.get_image_position(img, Atspi.CoordType.WINDOW)
    rect = Atspi.Image.get_image_extents(img, Atspi.CoordType.WINDOW)
    print(
        "image",
        size.x,
        size.y,
        pos.x,
        pos.y,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        flush=True,
    )
    assert (size.x, size.y, pos.x, pos.y) == (70, 32, 50, 120)
    assert (rect.x, rect.y, rect.width, rect.height) == (50, 120, 70, 32)
    assert Atspi.Image.get_image_description(img) == "Diagram"
    if "live" in sys.argv[2:]:
        for key in ["fixed", "private"]:
            assert Atspi.Accessible.get_editable_text_iface(ui[key]) is None
        edit = Atspi.Accessible.get_editable_text_iface(ui["text"])
        assert edit is not None and Atspi.EditableText.set_text_contents(edit, "A🦀B")
        assert content() == "A🦀B"
        assert Atspi.EditableText.insert_text(edit, 2, "π", 2)
        assert content() == "A🦀πB"
        Atspi.EditableText.copy_text(edit, 1, 2)
        assert Atspi.EditableText.delete_text(edit, 1, 3)
        assert content() == "AB"
        assert Atspi.EditableText.paste_text(edit, 2)
        assert content() == "AB🦀"
        assert not Atspi.EditableText.delete_text(edit, 10, 11)
        t = Atspi.Accessible.get_text_iface(ui["text"])
        assert Atspi.Text.get_text(t, 0, -1) == "AB🦀"
        pick = Atspi.Accessible.get_selection_iface(ui["choices"])
        assert pick and Atspi.Selection.get_n_selected_children(pick) == 1
        assert Atspi.Selection.is_child_selected(pick, 1)
        assert Atspi.Selection.select_child(pick, 2) and selection() == ["b", "c"]
        assert Atspi.Selection.deselect_selected_child(pick, 0) and selection() == ["c"]
        assert Atspi.Selection.select_all(pick) and selection() == ["a", "b", "c"]
        assert Atspi.Selection.clear_selection(pick) and selection() == []
        assert not Atspi.Selection.select_child(pick, 25)
        assert events() == ["text"] * 4 + ["choices"] * 4, events()
        print(
            "Live edited text, shared selection state and eight change events passed",
            flush=True,
        )
finally:
    server.terminate()
    try:
        server.wait(4)
    except subprocess.TimeoutExpired:
        server.kill()
        server.wait()
