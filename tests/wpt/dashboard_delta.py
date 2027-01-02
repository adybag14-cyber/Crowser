"""Audit two released URL and subtest archives without the original lab."""
import argparse
from collections import Counter
import csv
import gzip
import hashlib
from html import escape
import itertools
import json
from pathlib import Path

from dashboard_explorer import load_report
from dashboard_compare import KINDS, NAMES


def urls(folder):
    seen = set()
    with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as rows:
        for row in csv.DictReader(rows):
            key = (row["kind"], row["id"])
            if key in seen or key[0] not in KINDS:
                raise ValueError("Unknown or repeated URL")
            seen.add(key)
            yield key, tuple(row[k] for k in ("testdriver", "h3", "chrome_status", "chrome_complete",
                                               "chrome_reported", "chrome_pass_on_chrome")), row


def names(folder):
    meta = json.loads((folder / "subtests.json").read_bytes())
    file = folder / "subtests.jsonl.gz"
    if hashlib.sha256(file.read_bytes()).hexdigest() != meta["gzip_sha256"]:
        raise ValueError("Archive differs from manifest")
    sha = hashlib.sha256()
    seen = set()
    with gzip.open(file) as rows:
        for line in rows:
            sha.update(line)
            row = json.loads(line)
            key = (row["group"], row["url"])
            if key in seen:
                raise ValueError("Duplicate subtest block")
            seen.add(key)
            reported = {}
            for title, occurrence, rust, blood, chrome in row["subtests"]:
                if chrome is None:
                    continue
                if (title, occurrence) in reported:
                    raise ValueError("Duplicate name and occurrence")
                reported[title, occurrence] = (rust, blood, chrome)
            if reported:
                yield key, reported
    if sha.hexdigest() != meta["uncompressed_sha256"]:
        raise ValueError("Uncompressed archive digest differs")


def paired(first, second):
    for left, right in itertools.zip_longest(first, second):
        if left is None or right is None or left[0] != right[0]:
            raise ValueError("Different URL selection or order")
        yield left, right


def compare(before, after):
    old, current = load_report(before), load_report(after)
    if old["selection"] != current["selection"] or old["versions"]["chrome"] != current["versions"]["chrome"]:
        raise ValueError("Mismatched WPT inventory")
    counts = {k: Counter() for k in KINDS}
    changed_urls = {True: [], False: []}
    changed_names = bytearray()
    for (key, ref1, a), (_, ref2, b) in paired(urls(before), urls(after)):
        if ref1 != ref2:
            raise ValueError(f"Changed Chrome reference at {key}")
        counter = counts[key[0]]
        counter["ids"] += 1
        was, now, blood, chrome = (row[k + "_complete"] == "1" for row, k in (
            (a, "crowser"), (b, "crowser"), (b, "blood"), (b, "chrome")))
        if was != now:
            other = a if now else b
            status = other["crowser_status"]
            if status == "OK":
                status = f'{other["crowser_passes"]}/{other["crowser_reported"]} passed'
            changed_urls[now].append((NAMES[key[0]], status, key[1]))
        counter["old"] += was
        counter["crowser"] += now
        counter["blood"] += blood
        counter["chrome"] += chrome
        counter["gain"] += now and not was
        counter["loss"] += was and not now
        counter["blood_only"] += blood and not now
        counter["over_blood"] += now and not blood
        counter["chrome_only"] += chrome and not now
        counter["over_chrome"] += now and not chrome
    for (key, prior), (_, later) in paired(names(before), names(after)):
        if prior.keys() != later.keys():
            raise ValueError(f"Different Chrome subtest names at {key}")
        counter = counts[key[0]]
        for label, (rust, blood, chrome) in later.items():
            was, _, previous_chrome = prior[label]
            if previous_chrome != chrome:
                raise ValueError(f"Changed Chrome verdict at {key}")
            counter["chrome_reported"] += 1
            if (was == "PASS") != (rust == "PASS"):
                result = dict(group=key[0], url=key[1], name=label[0], occurrence=label[1],
                              earlier=was, now=rust, blood=blood, chrome=chrome)
                changed_names.extend((json.dumps(result, separators=(",", ":")) + "\n").encode())
            counter["old_names"] += was == "PASS"
            counter["crowser_passes_on_set"] += rust == "PASS"
            counter["blood_passes_on_set"] += blood == "PASS"
            counter["chrome_passes_on_set"] += chrome == "PASS"
            counter["named_gain"] += rust == "PASS" and was != "PASS"
            counter["named_loss"] += was == "PASS" and rust != "PASS"
            counter["named_over_blood"] += rust == "PASS" and blood != "PASS"
            counter["named_blood_only"] += blood == "PASS" and rust != "PASS"
            counter["named_chrome_only"] += chrome == "PASS" and rust != "PASS"
            counter["named_over_chrome"] += rust == "PASS" and chrome != "PASS"
    counts["total"] = sum(counts.values(), Counter())
    for k, values in counts.items():
        prior = old["total"] if k == "total" else old["groups"][k]
        now = current["total"] if k == "total" else current["groups"][k]
        if values["old"] != prior["crowser"] or values["old_names"] != prior["crowser_passes_on_set"]:
            raise ValueError("Earlier totals differ in " + k)
        for column in ("ids", "crowser", "blood", "chrome", "over_blood", "blood_only",
                       "over_chrome", "chrome_only", "chrome_reported", "crowser_passes_on_set",
                       "blood_passes_on_set", "chrome_passes_on_set"):
            if values[column] != now[column]:
                raise ValueError("Current totals differ for " + k + " " + column)
    versions = current["versions"]
    lines = [f"# Crowser {versions['crowser']} compared with {old['versions']['crowser']}", "",
             f"Both releases use the same {counts['total']['ids']:,} URLs and {counts['total']['chrome_reported']:,} "
             "Chrome subtests. Each subtest is identified by URL, exact name and occurrence. A gain means a new pass. "
             "A loss includes both a failed check and a pass that is no longer reported. "
             "Run-to-run variation, including timeouts, can also change these counts.", "",
             f"The control columns compare only the later Crowser with Blood {versions['blood']} "
             f"and Chrome {versions['chrome']}. The older report used Blood {old['versions']['blood']}. "
             "Each head-to-head column counts passes unique to one side of the indicated pair.", ""]
    for title, prefix, a, b in (("Complete URLs", "", "old", "crowser"),
                                ("Named subtests", "named_", "old_names", "crowser_passes_on_set")):
        lines += [f"## {title}", "",
                  "| Group | Earlier | Now | Gained | Lost | Net | Crowser over Blood | Blood over Crowser | Crowser over Chrome | Chrome over Crowser |",
                  "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
        for k, v in counts.items():
            fields = [f"{v[a]:,}", f"{v[b]:,}", f"{v[prefix+'gain']:,}", f"{v[prefix+'loss']:,}", f"{v[b]-v[a]:+,}"]
            fields += [f"{v[prefix+c]:,}" for c in ("over_blood", "blood_only", "over_chrome", "chrome_only")]
            lines.append("| " + NAMES.get(k, "Total") + " | " + " | ".join(fields) + " |")
        lines.append("")
    lines += ["[URL table](urls.csv.gz) · [Every named result](subtests.jsonl.gz) · [Offline explorer](explorer.html)", ""]
    total = counts["total"]
    if changed_names.count(b"\n") != total["named_gain"] + total["named_loss"]:
        raise ValueError("Different number of changed named outcomes")
    lines += ["## Individual changes", "",
              f"The [named changes](changed-names.jsonl.gz) contain {total['named_gain'] + total['named_loss']:,} JSON lines. "
              "Each line identifies a Chrome subtest and records its earlier and current Crowser results "
              "plus both current controls. A null means that the browser did not report the name.", "",
              "The lists below show the outcome in the run where the URL did not pass completely. "
              "For an OK harness the fraction counts local passing checks over local reported checks.", ""]
    for passed, kind, heading in [(False, "loss", "Lost passes"), (True, "gain", "New passes")]:
        rows = changed_urls[passed]
        if len(rows) != total[kind]:
            raise ValueError("Different number of changed URLs")
        lines += ["<details>", f"<summary>{heading} ({len(rows):,} URLs)</summary>", "",
                  "| Group | Incomplete outcome | URL |", "| --- | --- | --- |"]
        for group, status, url in rows:
            safe_url = escape(url).replace("|", "&#124;")
            lines.append(f"| {group} | {status} | <code>{safe_url}</code> |")
        lines += ["", "</details>", ""]
    return "\n".join(lines), bytes(changed_names)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    result, changes = compare(args.before, args.after)
    archive = args.after / "changed-names.jsonl.gz"
    target = args.after / "CHANGES.md"
    if args.check:
        if result != target.read_text(encoding="utf8") or gzip.decompress(archive.read_bytes()) != changes:
            raise ValueError("Comparison differs")
    else:
        archive.write_bytes(gzip.compress(changes, compresslevel=6, mtime=0))
        target.write_bytes(result.encode())
    print("\n".join(row for row in result.splitlines() if row.startswith("| Total ")))
