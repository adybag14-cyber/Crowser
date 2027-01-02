"""Compare complete WPT groups across Crowser builds with fixed reference inputs."""
import argparse
from collections import Counter, defaultdict
from contextlib import closing
import csv
import gzip
import io
import json
from pathlib import Path
import sqlite3

from dashboard_collect import verify_blood
from dashboard_compare import (NAMES, KINDS, RUN, HASHES, complete, decode, get_local, inventory,
                               local, named, observed)

PRODUCTS = ("earlier", "later", "blood", "chrome")
COLUMNS = ("before", "after", "gained", "lost", "new_reports", "lost_reports",
           "named_before", "named_after", "named_gained", "named_lost", "common",
           "common_gained", "common_lost", "blood_exclusive", "chrome_exclusive")


def delta(kind, rows):
    """Count gains and losses separately, including coverage that changed."""
    win = {key: complete(status, tests.items(), kind) for key, (status, tests, _) in rows.items()}
    early = rows["earlier"][1]
    late = rows["later"][1]
    reference = rows["chrome"][1].keys()
    original = early.keys() & reference
    current = late.keys() & reference
    common = original & current & rows["blood"][1].keys()
    before = {k for k in original if early[k] == "PASS"}
    after = {k for k in current if late[k] == "PASS"}
    gains, losses = after - before, before - after
    result = Counter(
        ids=1, before=int(win["earlier"]), after=int(win["later"]),
        gained=int(win["later"] and not win["earlier"]),
        lost=int(win["earlier"] and not win["later"]),
        new_reports=len(current-original), lost_reports=len(original-current),
        named_before=len(before), named_after=len(after),
        named_gained=len(gains), named_lost=len(losses),
        common=len(common), common_gained=len(gains & common), common_lost=len(losses & common),
        blood_exclusive=int(win["blood"] and not win["later"]),
        chrome_exclusive=int(win["chrome"] and not win["later"]),
        unavailable_before=int(rows["earlier"][0] in {"TIMEOUT", "EXTERNAL-TIMEOUT", "NOTRUN", "SKIP"}),
        unavailable_after=int(rows["later"][0] in {"TIMEOUT", "EXTERNAL-TIMEOUT", "NOTRUN", "SKIP"}),
        nominal_chrome=len(reference),
    )
    blank = any(rows[engine][2] and win[engine] for engine in ("later", "blood"))
    for engine in PRODUCTS:
        tests = rows[engine][1]
        result["common_" + engine] = sum(tests[k] == "PASS" for k in common)
        if kind == "reftest" and not blank:
            result["nonblank_" + engine] = int(win[engine])
    return result


def compare(lab, earlier, later, kinds=KINDS):
    selected = set(kinds)
    if not selected or not selected <= set(KINDS):
        raise ValueError("Choose one or more complete groups")
    before = json.loads((earlier/"comparison.json").read_bytes())
    after = json.loads((later/"comparison.json").read_bytes())
    selection, tests = inventory(lab)
    versions = {}
    for engine, report in (("earlier", before), ("later", after)):
        if (report["run"] != RUN or report["selection"] != selection or
                not selected <= set(report["groups"]) <= set(KINDS)):
            raise ValueError("Both reports must contain every requested group of the pinned run")
        versions[engine] = report["versions"]["crowser"]
        if report["versions"]["chrome"] != "159.0.8154.112":
            raise ValueError("Different Chrome version")
        verify_blood(report["versions"]["blood"], report["binaries"]["blood"])
    if before["binaries"]["blood"] != after["binaries"]["blood"]:
        raise ValueError("Different Blood control")
    versions.update(blood=before["versions"]["blood"], chrome=before["versions"]["chrome"])
    aggregate, groups, areas = Counter(), {}, defaultdict(Counter)
    output = io.StringIO(newline="")
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(("group", "id", "status_before", "status_after", *COLUMNS))
    with closing(sqlite3.connect((lab/"chrome-names.sqlite3").resolve().as_uri()+"?mode=ro", uri=True)) as db:
        if db.execute("SELECT run,source FROM report").fetchall() != [(RUN, HASHES["chrome159-full.json.gz"])]:
            raise ValueError("Unexpected Chrome data")
        for kind in KINDS:
            if kind not in selected:
                continue
            streams = {}
            for engine, report in (("earlier", before), ("later", after), ("blood", after)):
                product = "blood" if engine == "blood" else "crowser"
                receipt, path = local(lab, selection, kind, product, versions[engine])
                if receipt != report["evidence"][kind][product] or receipt["metadata"]["binary"] != report["binaries"][product]:
                    raise ValueError(f"Unexpected archive for {kind} {engine}")
                if engine == "blood" and receipt != before["evidence"][kind]["blood"]:
                    raise ValueError("Different Blood data")
                streams[engine] = iter(observed(path))
            counter = Counter()
            for test in tests:
                if test["kind"] != kind:
                    continue
                name = test["id"]
                status, blob = db.execute("SELECT status,subtests FROM chrome WHERE id=?", (name,)).fetchone()
                rows = {"chrome": (status, named(decode(blob)), False)}
                rows.update({key: get_local(stream, name) for key, stream in streams.items()})
                counts = delta(kind, rows)
                counter.update(counts)
                if kind == "test262":
                    area = "Test262/" + name.removeprefix("third_party/test262/test/").split("/")[0]
                else:
                    area = name.split("/")[0]
                areas[area].update(counts)
                if any(counts[k] for k in ("gained", "lost", "named_gained", "named_lost", "new_reports", "lost_reports")):
                    writer.writerow((kind, name, rows["earlier"][0], rows["later"][0], *(counts[k] for k in COLUMNS)))
            if any(next(it, None) is not None for it in streams.values()):
                raise ValueError(f"Extra records in {kind}")
            for prefix, report in (("before", before), ("after", after)):
                group = report["groups"][kind]
                if (counter["ids"], counter[prefix], counter["named_"+prefix], counter["nominal_chrome"]) != (
                        group["ids"], group["crowser"], group["crowser_passes_on_set"], group["chrome_reported"]):
                    raise ValueError(f"Report changed for {kind} {prefix}")
            groups[kind] = counter
            aggregate.update(counter)
            print(kind, counter["ids"], counter["gained"], counter["lost"], flush=True)
    if not aggregate["ids"] or set(groups) != selected:
        raise ValueError("Missing comparison groups")
    if selected == set(KINDS) and (aggregate["ids"] != 130328 or aggregate["nominal_chrome"] != 2286038):
        raise ValueError("Incomplete comparison")
    return {"run":RUN, "selection":selection, "versions":versions,
            "binaries":{key: obj["binaries"]["crowser"] for key,obj in (("earlier",before),("later",after))},
            "total":aggregate, "groups":groups, "areas":areas}, output.getvalue().encode()


def render(report):
    versions = report["versions"]
    totals = report["total"]
    included = [k for k in KINDS if k in report["groups"]]
    full = len(included) == len(KINDS)
    heading = "# Changes on the same WPT inventory" if full else "# Changes on selected complete WPT groups"
    scope = "" if full else "This partial comparison does not update the full-suite result. "
    lines = [heading, "",
             f"{scope}Crowser {versions['earlier']} and {versions['later']} ran on the same {totals['ids']:,} URLs. "
             "The subtest comparison uses each URL, exact name and duplicate occurrence in "
             f"[Chrome run {RUN}](https://wpt.fyi/api/runs?run_id={RUN}). "
             "Missing results, timeouts and skipped files remain misses. All Crowser and Blood results are local.", "",
             "## Gains and losses", "",
             "| Group | Earlier URLs | Later URLs | Gained | Lost | Earlier subtests | Later subtests | Gained | Lost |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for name, stats in [(NAMES[k], report["groups"][k]) for k in included] + [("All" if full else "Selected", totals)]:
        cols = ("before", "after", "gained", "lost", "named_before", "named_after", "named_gained", "named_lost")
        lines.append(f"| {name} | " + " | ".join(f"{stats[k]:,}" for k in cols) + " |")
    lines.extend(["", "## Reporting coverage", "",
                  f"The later build reported {totals['new_reports']:,} additional names and stopped reporting {totals['lost_reports']:,} "
                  "names from the fixed Chrome list. This includes changes in timeouts and test enumeration. "
                  f"Combined timeouts, skips and unavailable URL results changed from {totals['unavailable_before']:,} "
                  f"to {totals['unavailable_after']:,}.", "",
                  f"The two Crowser builds, Blood and Chrome all reported {totals['common']:,} identical subtests. "
                  f"On that common set, Crowser gained {totals['common_gained']:,} passes and lost {totals['common_lost']:,}.", "",
                  "| Browser | Passed on the four-way intersection |", "| --- | ---: |"])
    for product in PRODUCTS:
        label = "Crowser" if product in ("earlier", "later") else product.title()
        lines.append(f"| {label} {versions[product]} | {totals['common_'+product]:,} |")
    if "reftest" in included:
        lines += ["", "## Visual cross-check", "",
                  "Excluding every visual URL that passed with an all-white output from either the later Crowser or Blood "
                  f"leaves {totals['nonblank_later']:,} passes for Crowser and {totals['nonblank_blood']:,} for Blood. "
                  "This is a sensitivity check. The main report keeps the published criteria."]
    lines += ["",
              "## Areas with the largest changes in passing subtests", "",
              "| Area | Net URLs | Net subtests | Newly reported | No longer reported |",
              "| --- | ---: | ---: | ---: | ---: |"]
    for key, data in sorted(report["areas"].items(), key=lambda pair: (-abs(
            pair[1]["named_gained"]-pair[1]["named_lost"]), pair[0]))[:18]:
        lines.append(f"| {key} | {data['gained']-data['lost']:+,} | "
                     f"{data['named_gained']-data['named_lost']:+,} | {data['new_reports']:,} | {data['lost_reports']:,} |")
    lines += ["", "[Changed URLs](changed.csv.gz) · [Full breakdown](changes.json)", ""]
    return "\n".join(lines).encode()


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for opt in ("lab", "earlier", "later", "output"):
        p.add_argument("--"+opt, type=Path, required=True)
    p.add_argument("--check", action="store_true")
    p.add_argument("--groups", nargs="+", choices=KINDS, default=KINDS,
                   help="Compare only these complete groups. The default requires all seven.")
    a = p.parse_args()
    report, csv_bytes = compare(a.lab, a.earlier, a.later, a.groups)
    data = {"changed.csv.gz": csv_bytes, "changes.json": (json.dumps(report, indent=2, sort_keys=True)+"\n").encode(),
            "README.md": render(report)}
    if not a.check:
        a.output.mkdir(parents=True, exist_ok=True)
    for key, value in data.items():
        target = a.output/key
        if a.check:
            stored = target.read_bytes()
            if (gzip.decompress(stored) if key.endswith(".gz") else stored) != value:
                raise ValueError(f"Changed report in {key}")
        else:
            target.write_bytes(gzip.compress(value, compresslevel=6, mtime=0) if key.endswith(".gz") else value)
