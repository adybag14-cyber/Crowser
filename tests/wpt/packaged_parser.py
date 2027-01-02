"""Check the three shipped Linux x64 programs on the html5lib parser pages."""
from argparse import ArgumentParser
from collections import Counter
import csv
import gzip
import json
from pathlib import Path

from dashboard_collect import complete, rows, validate_meta, verify_blood
from dashboard_compare import named
from dashboard_inputs import DEST


ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "bench" / "wpt" / "0.3.4"
PREFIX = "html/syntax/parsing/html5lib_"
BUILDS = (("0.3.3", "ship33-syntax"), ("0.3.4", "ship34-syntax"), ("0.1.14", "ship-blood14-syntax"))


def collect(lab):
    result = {}
    for version, label in BUILDS:
        source = lab / "results" / label
        meta = json.loads(source.with_suffix(".meta.json").read_bytes())
        data = list(rows(source.with_suffix(".jsonl"), "testharness", "", version))
        result[version] = {"metadata": meta, "records": data}
    return gzip.compress(json.dumps(result, separators=(",", ":")).encode(), mtime=0)


def canonical(raw):
    # Worker scheduling may change both page and subtest completion order.
    # Preserve the occurrence number when the same name is repeated.
    result = {}
    for version, data in json.loads(gzip.decompress(raw)).items():
        pages = {}
        for url, status, pairs, blank in data["records"]:
            if url in pages:
                raise ValueError("Repeated parser URL")
            pages[url] = (status, named(pairs), blank)
        result[version] = (data["metadata"], pages)
    return result


def render(raw):
    study = json.loads(gzip.decompress(raw))
    ref = json.loads((DEST / "reference.json").read_bytes())
    with gzip.open(DEST / "chrome.csv.gz", "rt", encoding="utf8", newline="") as f:
        urls = {row["id"] for row in csv.DictReader(f)
                if row["kind"] == "testharness" and row["id"].startswith(PREFIX)}
    if len(urls) != 173:
        raise ValueError("Different parser inventory")
    first = {}
    counts = {}
    for version, _ in BUILDS:
        data = study[version]
        meta = data["metadata"]
        if version == "0.1.14":
            digest = meta["binary"]
            verify_blood(version, digest)
        else:
            builds = json.loads((ROOT / "bench" / "dev" / (version+"-downloads.json")).read_bytes())
            digest = builds["linux-musl-x64"]["binary_sha256"]
        validate_meta(meta, "testharness", ref["selection_sha256"], digest, version, prefix=PREFIX)
        if meta["concurrency"] != 4 or len(data["records"]) != len(urls):
            raise ValueError("Different concurrency or sample size")
        missing = urls.copy()
        for url, status, pairs, _ in data["records"]:
            missing.remove(url)
            series = named(pairs)
            if first.setdefault(url, series.keys()) != series.keys():
                raise ValueError("Different reported names at " + url)
            kind = url[len(PREFIX):].partition(".")[0]
            for key in (kind, "total"):
                row = counts.setdefault((version, key), Counter())
                row["urls"] += 1
                row["complete"] += complete(status, pairs, "testharness")
                row["named"] += len(series)
                row["passed"] += sum(code == "PASS" for code in series.values())
    lines = ["# Packaged browser checks on the HTML parser", "",
             "All three published Linux x64 executables ran the same 173 html5lib parser URLs with four "
             "local workers. The Crowser programs came from the musl archives. This is a separate check "
             "of the same-origin iterator fix. These outcomes never replace entries in the native CPU run.", "",
             "| Input | URLs | Checks | 0.3.3 URLs | 0.3.4 URLs | Blood 0.1.14 URLs | 0.3.3 checks | 0.3.4 checks | Blood checks |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for key, label in (("url", "Blob URL"), ("write", "Document write"),
                       ("write_single", "Character at a time"), ("total", "Total")):
        base = counts["0.3.4", key]
        fields = [base["urls"], base["named"]]
        fields += [counts[v, key][k] for k in ("complete", "passed") for v, _ in BUILDS]
        lines.append("| " + label + " | " + " | ".join(f"{n:,}" for n in fields) + " |")
    lines += ["", "An earlier cross-frame property reader provided array iteration for node lists but "
              "missed other iterable collections, including element attributes. The HTML parser checks "
              "walk the document in a child frame. Reading a missing iterator could stop that walk "
              "before a tree comparison. The release resolves the actual iterator in the child realm.", "",
              "A complete page requires an OK harness result and a pass on every reported subtest. "
              "The verifier compares exact subtest names and occurrences across the three runs.", "",
              "[All results](parser-packages.json.gz) · [Verifier](../../../tests/wpt/packaged_parser.py) · "
              "[Full WPT comparison](README.md)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = ArgumentParser(description=__doc__)
    p.add_argument("--lab", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    archive = OUT / "parser-packages.json.gz"
    dest = OUT / "PARSER.md"
    raw = collect(args.lab) if args.lab else archive.read_bytes()
    report = render(raw)
    if args.check:
        if canonical(raw) != canonical(archive.read_bytes()) or dest.read_text(encoding="utf8") != report:
            raise ValueError("Different parser package report")
    else:
        OUT.mkdir(parents=True, exist_ok=True)
        if args.lab:
            with archive.open("xb") as f:
                f.write(raw)
        dest.write_bytes(report.encode())
    print(report)
