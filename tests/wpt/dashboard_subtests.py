"""Export and search exact WPT subtest identities in the pinned three-browser study."""
import argparse
from collections import Counter
from contextlib import closing
import csv
import gzip
import hashlib
import json
from pathlib import Path
import sqlite3
import tempfile

from dashboard_collect import KNOWN
from dashboard_compare import NAMES, get_local, inventory, local, named, observed, tally
from dashboard_explorer import load_report
from dashboard_inputs import HASHES, KINDS, PIN, RUN, sha
from dashboard_names import decode

PRODUCTS = ("crowser", "blood", "chrome")
FIELDS = ("name", "occurrence", *PRODUCTS)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def join_names(rows):
    """Keep reference order. Include every local-only identity exactly once."""
    candidate, blood, chrome = (rows[k][1] for k in PRODUCTS)
    for key in chrome:
        yield [*key, candidate.get(key), blood.get(key), chrome[key]]
    for key in candidate:
        if key not in chrome:
            yield [*key, candidate[key], blood.get(key), None]
    for key in blood:
        if key not in chrome and key not in candidate:
            yield [*key, None, blood[key], None]


def verify_names(items, expected):
    """Reconstruct the three reports without collapsing repeated names."""
    rebuilt = {k: {} for k in PRODUCTS}
    for name, occurrence, *states in items:
        require(isinstance(name, str) and type(occurrence) is int and occurrence > 0,
                "Invalid subtest identity")
        require(len(states) == 3 and any(s is not None for s in states), "Missing outcomes")
        identity = name, occurrence
        for product, state in zip(PRODUCTS, states):
            if state is not None:
                require(state in KNOWN and identity not in rebuilt[product],
                        "Duplicate or unknown result")
                rebuilt[product][identity] = state
    for product in PRODUCTS:
        require(rebuilt[product] == expected[product][1], "Lost a named result for "+product)


def rows_for_group(db, lab, report, kind, selection, tests, table):
    streams = {}
    for engine in ("crowser", "blood"):
        receipt, archive = local(lab, selection, kind, engine, report["versions"][engine])
        require(receipt == report["evidence"][kind][engine] and
                receipt["metadata"]["binary"] == report["binaries"][engine],
                "Wrong input archive for "+kind+" "+engine)
        streams[engine] = iter(observed(archive))
    counts = Counter()
    for test in tests:
        if test["kind"] != kind:
            continue
        url = test["id"]
        info = next(table, None)
        require(info and (info["kind"], info["id"]) == (kind, url), "URL mismatch for "+url)
        record = db.execute("SELECT status, subtests FROM chrome WHERE id=?", (url,)).fetchone()
        require(record, "Chrome URL missing from index")
        rows = {"chrome": (record[0], named(decode(record[1])), False)}
        rows.update({k: get_local(s, url) for k, s in streams.items()})
        stats = tally(kind, rows)
        counts.update(stats)
        for k in PRODUCTS:
            require(info[k+"_status"] == rows[k][0] and
                    int(info[k+"_complete"]) == stats[k] and
                    int(info[k+"_reported"]) == stats[k+"_reported"] and
                    int(info[k+"_passes"]) == stats[k+"_subpasses"] and
                    int(info[k+"_pass_on_chrome"]) == stats[k+"_passes_on_set"] and
                    int(info[k+"_match"]) == stats[k+"_matches"] and
                    int(info[k+"_missed_chrome_passes"]) == stats[k+"_missed_passes"],
                    "Changed counts on "+url)
        items = list(join_names(rows))
        verify_names(items, rows)
        if items:
            yield {"group": kind, "url": url, "subtests": items}
    require(all(next(s, None) is None for s in streams.values()), "Surplus outcome")
    require(dict(counts) == report["groups"][kind], "Group totals changed for "+kind)


def records(lab, folder, report):
    selection, tests = inventory(lab)
    require(selection == report["selection"], "Wrong pinned selection")
    db_url = (lab/"chrome-names.sqlite3").resolve().as_uri()+"?mode=ro"
    with closing(sqlite3.connect(db_url, uri=True)) as db, gzip.open(
            folder/"urls.csv.gz", "rt", encoding="utf8", newline="") as src:
        require(db.execute("SELECT run,source FROM report").fetchall() ==
                [(RUN, HASHES["chrome159-full.json.gz"])], "Wrong Chrome index")
        table = csv.DictReader(src)
        for kind in KINDS:
            yield from rows_for_group(db, lab, report, kind, selection, tests, table)
        require(next(table, None) is None, "Unexpected URL rows")


def summary(report, audit):
    total = report["total"]
    names = total["chrome_reported"]
    versions = report["versions"]
    labels = [p.title()+" "+versions[p] for p in PRODUCTS]
    lines = [
        "# Named WPT results for Crowser "+versions["crowser"], "",
        f"The reference is [Chrome run {RUN}](https://wpt.fyi/api/runs?run_id={RUN}) "
        f"on [WPT {PIN[:10]}](https://github.com/web-platform-tests/wpt/tree/{PIN}). "
        f"The same **{names:,} named checks** form the denominator for each browser. "
        "A match needs the same URL, name and occurrence number. Missing results receive zero credit. "
        "A passing check still counts on a page with other failing checks.", "",
        "[All named outcomes](subtests.jsonl.gz) · [URL scores and limitations](README.md) · "
        "[Every URL](urls.csv.gz) · [Archive identity](subtests.json)", "",
        "## Passes by group", "",
        "| Group | Reference checks | "+" | ".join(labels)+" |",
        "| --- | ---: | ---: | ---: | ---: |"]
    for label, counts in [(NAMES[k], report["groups"][k]) for k in KINDS] + [("Total", total)]:
        count = counts["chrome_reported"]
        values = [f"{counts[k+'_passes_on_set']:,}" if count else "—" for k in PRODUCTS]
        lines.append(f"| {label} | {count:,} | " + " | ".join(values) + " |")
    lines += ["", "Screen and print references and crash tests have page outcomes only. "
              "A dash means the reference reported no named checks in that group.", "",
              "## Reporting coverage", "",
              "| Browser | Passes | Rate | Matched non-passes | Missing names | Other reported names |",
              "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for k, label in zip(PRODUCTS, labels):
        passed = total[k+"_passes_on_set"]
        missed = total[k+"_matches"]-passed
        lines.append(f"| {label} | {passed:,} | {100*passed/names:.2f}% | {missed:,} | "
                     f"{total[k+'_missing']:,} | {total[k+'_extra']:,} |")
    lines += ["", f"All three browsers reported {total['common']:,} identical subtest identities. "
              f"On that smaller set Crowser passed {total['crowser_common']:,}, "
              f"Blood passed {total['blood_common']:,} and Chrome passed {total['chrome_common']:,}. "
              "The headline result keeps every Chrome name.", "",
              "## Inspect a subtest", "",
              f"The gzip archive contains {audit['urls']:,} JSON lines and "
              f"{audit['identities']:,} distinct subtest identities. Each line holds one URL with named "
              "outcomes from at least one browser. The union includes names observed only locally. "
              "The URL table contains the remaining pages, including visual references.", "",
              "Each object contains `group`, `url` and `subtests`. The order inside each subtest array is "
              "`[name, occurrence, crowser, blood, chrome]`. Occurrence starts at one for each exact "
              "name within the URL. `null` means no report and differs from an explicit `NOTRUN`. "
              "Names with a null Chrome outcome are preserved outside the headline denominator.", "",
              "Run the following from the repository root to search by URL or subtest name.", "",
              '~~~sh', "python3 tests/wpt/dashboard_subtests.py search "
              f"bench/wpt/{versions['crowser']}/subtests.jsonl.gz 'font-style' --limit 10", '~~~', ""]
    return "\n".join(lines).encode()


def publish(lab, folder, check):
    report = load_report(folder)
    require(set(report["versions"]) == set(PRODUCTS), "Expected all three browsers")
    audit = dict(run=RUN, pin=PIN, fields=FIELDS, urls=0, identities=0, reference=0, common=0)
    digest = hashlib.sha256()
    target = folder/"subtests.jsonl.gz"
    files = [target, folder/"subtests.json", folder/"SUBTESTS.md"]
    if not check and any(p.exists() for p in files):
        raise FileExistsError("Use a fresh report folder or --check")
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        new = Path(temp)/target.name
        context = (gzip.open(target, "rb") if check else
                   gzip.GzipFile(filename=str(new), mode="xb", compresslevel=6, mtime=0))
        with context as f:
            for row in records(lab, folder, report):
                items = row["subtests"]
                audit["urls"] += 1
                audit["identities"] += len(items)
                audit["reference"] += sum(r[4] is not None for r in items)
                audit["common"] += sum(None not in r[2:] for r in items)
                line = (json.dumps(row, separators=(",", ":"))+"\n").encode()
                digest.update(line)
                if check:
                    require(f.readline() == line, "Subtest mismatch at "+row["url"])
                else:
                    f.write(line)
            if check:
                require(not f.read(1), "Extra data in archive")
        require(audit["reference"] == report["total"]["chrome_reported"] and
                audit["common"] == report["total"]["common"], "Changed named coverage")
        audit.update(uncompressed_sha256=digest.hexdigest(), gzip_sha256=sha(target if check else new))
        data = [(json.dumps(audit, indent=2, sort_keys=True)+"\n").encode(), summary(report,audit)]
        if check:
            require(all(p.read_bytes() == raw for p,raw in zip(files[1:],data)), "Stale subtest evidence")
        else:
            new.rename(target)
            for p,raw in zip(files[1:],data):
                with p.open("xb") as out:
                    out.write(raw)
    print(json.dumps(audit, sort_keys=True))


def search(archive, text, limit):
    needle = text.casefold()
    with gzip.open(archive, "rb") as source:
        for line in source:
            row = json.loads(line)
            match_url = needle in row["url"].casefold()
            for item in row["subtests"]:
                if match_url or needle in item[0].casefold():
                    print(json.dumps({"group":row["group"], "url":row["url"], **dict(zip(FIELDS,item))}))
                    limit -= 1
                    if not limit:
                        return


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    build = sub.add_parser("export")
    build.add_argument("--lab", type=Path, required=True)
    build.add_argument("folder", type=Path)
    build.add_argument("--check", action="store_true")
    lookup = sub.add_parser("search")
    lookup.add_argument("archive", type=Path)
    lookup.add_argument("text")
    lookup.add_argument("--limit", type=int, default=20)
    args = parser.parse_args()
    if args.command == "export":
        publish(args.lab, args.folder, args.check)
    else:
        if args.limit < 1:
            parser.error("--limit must be positive")
        search(args.archive, args.text, args.limit)
