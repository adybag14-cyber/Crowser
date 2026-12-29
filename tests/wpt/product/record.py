"""Record the exact runner, binary and selection before invoking wptrunner."""
import hashlib
import json
from pathlib import Path
import sys


def digest(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        for data in iter(lambda: f.read(262144), b""):
            h.update(data)
    return h.hexdigest()


binary, kind, label, jobs, version, *paths = sys.argv[1:]
source = digest("manifest-retained")
if source != "3dbb3fb7a2adaa5bedb0d1cc6a98e489e83a9c84e3d744388b5d2d3b19e102a5":
    raise ValueError("WPT manifest changed")
with (Path("results") / (label + ".meta.json")).open("x") as f:
    json.dump(dict(run=5112853464612864, engine=binary, binary=digest(binary),
                   group=kind, selection=digest("list.json"), version=version,
                   manifest=source, concurrency=int(jobs), paths=paths,
                   runner=digest("run_product.sh"), product=digest("product/crowser_product.py"),
                   entry=digest("product/start_product.py")), f, sort_keys=True)
    f.write("\n")
