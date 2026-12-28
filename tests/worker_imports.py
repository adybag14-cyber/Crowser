"""Exercise imported error attribution, blob capture and error propagation."""
from pathlib import Path
import sys

from frame_policy import Handler, origin
from stylesheet_origins import evaluate


class Scripts(Handler):
    def do_GET(self):
        scripts = {
            "/": "<!doctype html><title>workers</title>",
            "/syntax": "1 + ;",
            "/fail": "throw new Error('worker failed')",
            "/notjs": "postMessage('unexpected')",
            "/missing": "postMessage('unexpected')",
            "/caller": """
self.onerror = (msg, file, line, col, error) => {
    postMessage([error.name, new URL(file).pathname, line]);
    return true;
};
onmessage = ({data}) => {
    try { importScripts("/syntax") } catch {}
    importScripts(data);
};
""",
            "/blobs": """
const url = source => URL.createObjectURL(new Blob([source], {type:'text/javascript'}));
const target = url("postMessage('ran')");
const revoke = url('URL.revokeObjectURL(' + JSON.stringify(target) + ')');
importScripts(revoke, target);
try { importScripts(target) } catch (e) { postMessage(e.name) }
""",
        }
        body = scripts[self.path].encode()
        self.send_response(404 if self.path == "/missing" else 200)
        self.send_header("Content-Type", "text/html" if self.path in ("/", "/notjs") else "text/javascript")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve())
    with origin(Scripts) as (_, base), origin(Scripts) as (_, other):
        out = evaluate(binary, base + "/", """(async () => {
            const w = new Worker('/caller');
            function run(url) {
                return new Promise((resolve,reject) => {
                    w.onmessage = e => resolve(e.data);
                    w.onerror = reject;
                    w.postMessage(url);
                });
            }
            const site = await run('/syntax'), cross = await run(%r);
            w.terminate();
            const blobs = new Worker('/blobs');
            const events = await new Promise((resolve,reject) => {
                const results = [];
                blobs.onmessage = e => {
                    results.push(e.data);
                    if (results.length === 2) resolve(results);
                };
                blobs.onerror = reject;
            });
            blobs.terminate();
            let leaked=0;
            window.onerror=()=>{leaked++;return true;};
            const startup=await Promise.all(["/syntax","/notjs","/missing"].map(path=>new Promise(resolve=>{
                const candidate = new Worker(path);
                candidate.onerror=()=>{ resolve("error") };
                candidate.onmessage=()=>resolve("message");
            })));
            const owner = await new Promise(resolve => {
                window.onerror = (_, file) => { resolve(new URL(file).pathname); return true; };
                new Worker('/fail');
            });
            return [site, cross, events, owner, startup, leaked];
        })()""" % (other + "/syntax"))
        assert out == [["SyntaxError", "/syntax", 1], ["NetworkError", "/caller", 8],
                       ["ran", "NetworkError"], "/fail", ["error", "error", "error"], 0], out
    print("Imported exception identity, muted origins, blob capture and worker propagation passed")
