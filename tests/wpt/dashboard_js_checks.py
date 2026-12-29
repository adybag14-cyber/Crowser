"""Compare complete Test262 prefixes to a frozen full run. Keep the scores separate."""
import argparse
from collections import Counter
import csv
import gzip
import io
import json
from pathlib import Path
import re

from dashboard_collect import BLOOD, complete, direct, inventory, validate_meta
from dashboard_inputs import PIN, RUN, sha


def load_run(lab, label, binary, selection, urls, *, focused=False):
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", label):
        raise ValueError("Invalid local label")
    root = lab / "results"
    meta = json.loads((root / (label + ".meta.json")).read_bytes())
    prefix = meta["prefix"]
    if focused != bool(prefix) or meta["limit"] != 0:
        raise ValueError("Wrong selection for " + label)
    # A focus run may only narrow the inventory by a literal URL prefix.
    # Validate that filter separately, then use the full-run identity checks.
    expected = {url for url in urls if url.startswith(prefix)}
    if not expected:
        raise ValueError("Empty selection for " + label)
    validate_meta(meta, "test262", selection, binary, None, prefix=prefix)
    path = root / (label + ".jsonl")
    rows = {}
    with path.open("rb") as stream:
        for line in stream:
            url, status, pairs, _ = direct(json.loads(line), "test262")
            if url not in expected:
                raise ValueError("Unexpected or repeated URL " + url)
            expected.remove(url)
            if pairs and (len(pairs) != 1 or pairs[0][0] != "Test"):
                raise ValueError("Unexpected Test262 subtest " + url)
            rows[url] = ("PASS" if complete(status, pairs, "test262") else
                         status if status != "OK" else pairs[0][1] if pairs else "EMPTY")
    if expected:
        raise ValueError(f"{label} lacks {len(expected)} URLs")
    digest = dict(prefix=prefix, urls=len(rows), sha256=sha(path), executable=binary,
                  counts=dict(Counter(rows.values())), workers=meta["concurrency"])
    return rows, digest


def compare(reference, candidate):
    gain = sum(v == "PASS" and reference[k] != "PASS" for k, v in candidate.items())
    lost = sum(v != "PASS" and reference[k] == "PASS" for k, v in candidate.items())
    return dict(passed=sum(reference[k] == "PASS" for k in candidate), gained=gain, lost=lost)


def render(lab, baseline, original, candidate, labels):
    selection, tests = inventory(lab)
    urls = {item["id"] for item in tests if item["kind"] == "test262"}
    comparison = dict(run=RUN, revision=PIN, selection=selection, groups={})
    digest = sha(candidate)
    changes = {}
    for label in labels:
        results, record = load_run(lab, label, digest, selection, urls, focused=True)
        if changes.keys() & results.keys():
            raise ValueError("Overlapping selections")
        changes.update(results)
        comparison["groups"][label] = record
    before, rev = load_run(lab, baseline, sha(original), selection, urls)
    blood, control = load_run(lab, "fyi-blood112-test262", BLOOD, selection, urls)
    comparison.update(
        baseline=rev, blood=control, urls=len(changes), passes=Counter(changes.values())["PASS"],
        vs_baseline=compare(before, changes), vs_blood=compare(blood, changes),
    )
    output = io.StringIO(newline="")
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["url", "baseline", "blood", "development"])
    for url in sorted(changes):
        writer.writerow([url, before[url], blood[url], changes[url]])
    return output.getvalue().encode(), comparison


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab", type=Path, required=True)
    parser.add_argument("--baseline", required=True)
    parser.add_argument("--original", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("labels", nargs="+")
    args = parser.parse_args()
    data, summary = render(args.lab, args.baseline, args.original, args.candidate, args.labels)
    folder = args.output
    archive = folder / "pages.csv.gz"
    meta = folder / "checks.json"
    if args.check:
        if gzip.decompress(archive.read_bytes()) != data or json.loads(meta.read_bytes()) != summary:
            raise ValueError("Diagnostic evidence changed")
    else:
        folder.mkdir(exist_ok=True, parents=True)
        archive.write_bytes(gzip.compress(data, mtime=0))
        meta.write_text(json.dumps(summary, sort_keys=True, indent=2) + "\n", encoding="utf8")
    print(summary["passes"], "/", summary["urls"], "against baseline", summary["vs_baseline"],
          "against Blood", summary["vs_blood"])


if __name__ == "__main__":
    main()
