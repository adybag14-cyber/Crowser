"""Generate the supplementary IndexedDB inventory with the regular WPT selection policy."""
import sys
import json
import tempfile
from pathlib import Path
import choose


if __name__ == "__main__":
    if len(sys.argv) != 3 or Path(sys.argv[2]).name != "indexed-list.json":
        raise SystemExit("Use choose_indexed.py manifest-indexed.json indexed-list.json")
    doc = json.loads(Path(sys.argv[1]).read_bytes())
    if set(doc["items"]["testharness"]) != {"IndexedDB"}:
        raise ValueError("Expected a manifest limited to the IndexedDB directory")
    # WPT omits empty categories from a directory-specific manifest.
    for kind in ("reftest", "crashtest"):
        doc["items"].setdefault(kind,{})
    choose.ROOTS = ["IndexedDB"]
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "manifest.json"
        source.write_text(json.dumps(doc),encoding="utf8")
        sys.argv[1] = str(source)
        choose.main()
