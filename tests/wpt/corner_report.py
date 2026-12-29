"""Audit visible output on the pinned corner-shape variants after enabling DOMRectReadOnly."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path

from compare import ROOT, read

PREFIX = "css/css-borders/corner-shape/render-corner-shape.html?"
VERSIONS = ("0.3.1-dev.7", "0.3.1-dev.8")


def export(lab, versions):
    raw = {}
    for version in versions:
        index = int(version.split(".")[-1])
        binary = lab / f"independentjs{index:02}"
        sha = hashlib.sha256(binary.read_bytes()).hexdigest()
        if sha != read(version)[0]["crowser_sha256"]:
            raise ValueError(f"Build mismatch for {binary.name}")
        path = lab / f"js301/corner16native{index:02}.log"
        rows = [json.loads(line) for line in path.read_text(encoding="utf8").splitlines()]
        raw[version] = dict(binary_sha256=sha, rows=sorted(rows, key=lambda r:r["id"]))
    return gzip.compress(json.dumps(raw, sort_keys=True, separators=(",", ":")).encode(), mtime=0)


def render(raw, versions):
    lines = [
        "# Visible output on CSS corner shapes", "",
        "The pinned main inventory contains 113 variants of the same test. Each constructs an element and "
        "an independent canvas reference. Both pages use DOMRectReadOnly. The earlier engine rejected the "
        "constructor and both sides were white. The next version draws the examples and exposes differences "
        "in border, shadow and clip geometry. The [primary comparison](README.md) retains the losses.", "",
        "| Build | Files | Both white | Both have visible pixels | WPT passes | Diagnostic matches |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    data = json.loads(gzip.decompress(raw))
    for version in versions:
        meta, primary = read(version)
        records = data[version]["rows"]
        keys = sorted(path for kind,path in primary if kind=="reftest" and path.startswith(PREFIX))
        if (len(keys) != 113 or keys != [r["id"] for r in records]
                or data[version]["binary_sha256"] != meta["crowser_sha256"]):
            raise ValueError("Mismatched WPT IDs or executable")
        white = visible = passed = matched = 0
        for i, r in enumerate(records):
            if not (i == r["i"] and 0 <= r["delta"] <= 255 and all(
                    0 <= r[k] <= 800*600 for k in ("pixels", "actual", "reference"))):
                raise ValueError(r)
            ok = r["pixels"] == 0 or (r["delta"] <= 112 and r["pixels"] <= 662)
            if (ok != r["ok"] or (r["pixels"]==0) != (r["delta"]==0)
                    or abs(r["actual"]-r["reference"]) > r["pixels"]):
                raise ValueError(r)
            white += r["actual"] == r["reference"] == 0
            visible += r["actual"] > 0 and r["reference"] > 0
            matched += ok
            passed += primary["reftest",r["id"]]["crowser"] in ("pass", "pass-blank")
        lines.append(f"| {version} | {len(records)} | {white} | {visible} | {passed} | {matched} |")
    lines += ["", "The [raw audit](corner-pixels.json.gz) counts every RGBA pixel different from opaque white. "
              "It also records the maximum channel difference and number of differing pixels. The diagnostic "
              "uses the unchanged page, URL parameters and canvas reference on a local HTTP server with an "
              "800 × 600 viewport. The pinned manifest permits differences of at most 112 levels over at most "
              "662 pixels for these files. No diagnostic result replaces a WPT score.", "",
              "[Reproduction instructions](../../../tests/wpt/README.md#corner-shape-pixel-audit)", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--lab", type=Path)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--latest", type=int, help="Compare an additional later development build")
    args = parser.parse_args()
    if args.check == bool(args.lab):
        parser.error("Choose either --lab DIRECTORY or --check")
    versions = VERSIONS
    if args.latest is not None:
        if args.latest <= 8:
            parser.error("Choose a later development build")
        if args.latest > 10:
            versions = (*versions, "0.3.1-dev.10")
        versions = (*versions, f"0.3.1-dev.{args.latest}")
    out = ROOT / versions[-1]
    audit = out / "corner-pixels.json.gz"
    report = out / "CORNERS.md"
    raw = audit.read_bytes() if args.check else export(args.lab, versions)
    text = render(raw, versions)
    if args.check:
        if report.read_text(encoding="utf8") != text:
            raise ValueError("Stale corner audit")
    else:
        audit.write_bytes(raw)
        report.write_bytes(text.encode())
    print(text)


if __name__ == "__main__":
    main()
