"""Compare exact URL and named subtest identities on the pinned wpt.fyi inventory."""
import argparse
from collections import Counter
from contextlib import closing
import csv
import gzip
import io
import json
import lzma
from pathlib import Path
import sqlite3

from dashboard_collect import BLOOD_RELEASES, complete, inventory, validate_meta, verify_blood
from dashboard_inputs import HASHES, KINDS, RUN, sha
from dashboard_names import decode

TITLES = ("testharness","Test262","Visual","Crash","Print","WebDriver","Accessibility")
NAMES = dict(zip(KINDS,TITLES))


def named(pairs):
    """Do not merge duplicated subtest names or depend on test order."""
    counts = Counter()
    result = {}
    for name,code in pairs:
        counts[name] += 1
        result[name,counts[name]] = code
    return result


def local(lab,selection,kind,product,version):
    root = lab/"normalized"/(product+"-"+version)
    receipt = json.loads((root/(kind+".json")).read_bytes())
    meta = receipt["metadata"]
    validate_meta(meta,kind,selection,meta["binary"],version)
    if (receipt["product"],receipt["version"])!=(product,version):
        raise ValueError("Product or version changed")
    if product == "blood":
        verify_blood(version, meta["binary"])
    archive = root/(kind+".jsonl.xz")
    if sha(archive)!=receipt["archive_sha256"]:
        raise ValueError("Local outcomes changed")
    return receipt,archive


def observed(archive):
    with lzma.open(archive,"rb") as f:
        for line in f:
            yield json.loads(line)


def get_local(iterator,name):
    record = next(iterator,None)
    if record is None or record[0]!=name:
        raise ValueError(f"Expected exactly one row for {name!r}")
    _,status,pairs,blank = record
    return status,named(pairs),blank


def tally(kind,rows):
    result = Counter(ids=1)
    ref_names = rows["chrome"][1]
    ref_pass = {k for k,v in ref_names.items() if v=="PASS"}
    successes = {}
    for browser,(status,tests,blank) in rows.items():
        win = complete(status,tests.items(),kind)
        successes[browser] = win
        passed = {k for k,v in tests.items() if v=="PASS"}
        result[browser] += int(win)
        result[browser+"_reported"] += len(tests)
        result[browser+"_subpasses"] += len(passed)
        result[browser+"_matches"] += len(ref_names.keys() & tests.keys())
        result[browser+"_passes_on_set"] += len(ref_names.keys() & passed)
        result[browser+"_missing"] += len(ref_names.keys() - tests.keys())
        result[browser+"_extra"] += len(tests.keys() - ref_names.keys())
        result[browser+"_missed_passes"] += len(ref_pass - passed)
        result[browser+"_timeouts"] += int(status in {"TIMEOUT","EXTERNAL-TIMEOUT"})
        result[browser+"_unavailable"] += int(status in {"NOTRUN","SKIP"})
        result[browser+"_errors"] += int(status in {"ERROR","CRASH","INTERNAL-ERROR"})
        result[browser+"_blank"] += int(blank and win)
        result[browser+"_suberrors"] += sum(v in {"ERROR","NOTRUN","SKIP"} for v in tests.values())
    if "crowser" in rows:
        for peer in ("chrome","blood"):
            result[peer+"_only"] += int(successes[peer] and not successes["crowser"])
            result["over_"+peer] += int(successes["crowser"] and not successes[peer])
        result["either_only"] += int((successes["chrome"] or successes["blood"]) and not successes["crowser"])
        common = ref_names.keys() & rows["blood"][1].keys() & rows["crowser"][1].keys()
        result["common"] += len(common)
        for browser,(_,tests,_) in rows.items():
            result[browser+"_common"] += sum(tests[k]=="PASS" for k in common)
    return result


def compare(lab,versions,groups):
    selection,tests = inventory(lab)
    table = io.StringIO(newline="")
    headers = ["kind","id","testdriver","h3"]
    for browser in versions:
        headers += [browser+"_"+k for k in ("status","complete","blank","passes","reported","match","pass_on_chrome","missed_chrome_passes")]
    writer = csv.writer(table,lineterminator="\n")
    writer.writerow(headers)
    output = dict(run=RUN,selection=selection,versions=versions,groups={},evidence={},binaries={})
    total = Counter()
    with closing(sqlite3.connect((lab/"chrome-names.sqlite3").resolve().as_uri()+"?mode=ro",uri=True)) as db:
        if db.execute("SELECT run,source FROM report").fetchall()!=[(RUN,HASHES["chrome159-full.json.gz"])]:
            raise ValueError("A different Chrome report was indexed")
        for kind in KINDS:
            if kind not in groups:
                continue
            sequence = {}
            output["evidence"][kind] = {}
            for engine,version in versions.items():
                if engine=="chrome":
                    continue
                receipt,path = local(lab,selection,kind,engine,version)
                binary = receipt["metadata"]["binary"]
                if output["binaries"].setdefault(engine,binary)!=binary:
                    raise ValueError("A browser changed builds between groups")
                output["evidence"][kind][engine] = receipt
                sequence[engine] = iter(observed(path))
            stats = Counter()
            for test in tests:
                if test["kind"]!=kind:
                    continue
                name = test["id"]
                ref = db.execute("SELECT status,subtests FROM chrome WHERE id=?",(name,)).fetchone()
                if ref is None:
                    raise ValueError("Missing Chrome row "+name)
                rows = {"chrome":(ref[0],named(decode(ref[1])),False)}
                for engine,iterator in sequence.items():
                    rows[engine] = get_local(iterator,name)
                values = tally(kind,rows)
                stats.update(values)
                fields = [kind,name,int(test["driver"]),int(test.get("h3",False))]
                for browser,(status,pairs,blank) in rows.items():
                    fields += [status,values[browser],int(blank),values[browser+"_subpasses"],len(pairs),
                               values[browser+"_matches"],values[browser+"_passes_on_set"],values[browser+"_missed_passes"]]
                writer.writerow(fields)
            for engine,iterator in sequence.items():
                if next(iterator,None) is not None:
                    raise ValueError(f"Extra {engine} {kind} outcome")
                counts = output["evidence"][kind][engine]["counts"]
                if (stats["ids"],stats[engine],stats[engine+"_reported"],stats[engine+"_subpasses"])!=(
                        counts["ids"],counts["complete"],counts["reported"],counts["passed"]):
                    raise ValueError(f"Local counts changed for {engine} {kind}")
            output["groups"][kind] = stats
            total.update(stats)
            print(kind,stats["ids"],[stats[k] for k in versions],flush=True)
    if len(groups)==len(KINDS) and (total["ids"],total["chrome"],total["chrome_reported"],total["chrome_subpasses"])!=(
            130328,117148,2286038,2221027):
        raise ValueError("Full Chrome reference totals changed")
    output["total"] = total
    return output,table.getvalue().encode("utf-8")


def render(report):
    groups = report["groups"]
    engines = report["versions"]
    has_candidate = "crowser" in engines
    names = {"blood":"Blood", "chrome":"Chrome","crowser":"Crowser"}
    included = [k for k in KINDS if k in groups]
    all_rows = [(NAMES[k],groups[k]) for k in included]+[("Total",report["total"])]
    total = report["total"]
    full = len(groups)==len(KINDS)
    coverage = "All seven groups" if full else "Partial comparison"
    title = f"# {coverage} on the wpt.fyi inventory"
    lines = [title,"",f"Local test inventory covers **{total['ids']:,} of 130,328 URLs**. "
        f"The Chrome reference is [run {RUN}](https://wpt.fyi/api/runs?run_id={RUN}) on Ubuntu 22.04. "
        "The independent headless browsers ran locally on Linux. No local results have been uploaded to wpt.fyi.",""]
    if not full:
        lines += ["Unmeasured groups remain open. A partial comparison cannot establish a whole-suite lead.",""]
    if has_candidate:
        lines += ["## Complete URLs","",
                  "| Group | URLs | Crowser | Blood | Chrome | Crowser minus Blood | Crowser minus Chrome |",
                  "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
        for name,c in all_rows:
            lines.append(f"| {name} | {c['ids']:,} | {c['crowser']:,} | {c['blood']:,} | {c['chrome']:,} | "
                         f"{c['crowser']-c['blood']:+,} | {c['crowser']-c['chrome']:+,} |")
        lines += ["",f"Crowser missed {total['blood_only']:,} URLs that Blood passed and {total['chrome_only']:,} "
                  f"that Chrome passed. There were {total['either_only']:,} distinct misses against either control.",""]
    else:
        lines += ["| Group | URLs | Blood | Chrome |","| --- | ---: | ---: | ---: |"]
        for name,c in all_rows:
            lines.append(f"| {name} | {c['ids']:,} | {c['blood']:,} | {c['chrome']:,} |")
        lines += [""]
    lines += ["An OK harness or protocol page must have at least one reported subtest and all must pass. "
              "Visual, print and crash pages use their own page outcome. Timeouts, skipped tests and unavailable results remain misses.",
              "","## Named subtests","",
              "Matching uses the exact URL, subtest name and occurrence index within duplicate names. "
              "Every browser is scored against the same list of names reported by Chrome. Additional local names are reported separately. "
              "A missing name earns zero on that list. The count of passing subtests includes passes on partially failing pages.","",
              "| Browser | Passed on Chrome list | Chrome list size | Missing names | Extra names | All local or published passes | All reports |",
              "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for b in reversed(engines):
        lines.append(f"| {names[b]} {engines[b]} | {total[b+'_passes_on_set']:,} | {total['chrome_reported']:,} | "
                     f"{total[b+'_missing']:,} | {total[b+'_extra']:,} | {total[b+'_subpasses']:,} | {total[b+'_reported']:,} |")
    if has_candidate:
        lines += ["",f"All three reported **{total['common']:,}** matching subtests. "
                  f"Crowser passed {total['crowser_common']:,}, Blood {total['blood_common']:,} and Chrome {total['chrome_common']:,} of those."]
    lines += ["","## Limitations","",
              "The published and local environments differ. The local CLI uses direct navigation for testharness, Test262, crash checks and screen references. "
              "The direct runner lacks a testdriver action bridge and HTTP/3 transport. Driver-dependent URLs remain flagged in the inventory. "
              "The print runner uses each browser’s own PDFs at 5 × 3 inches with half-inch margins and the same PDFium rasterizer. "
              "WebDriver and platform accessibility use upstream wptrunner in private namespaces.","",
              "| Browser | URL timeouts | URL errors and crashes | Skipped or unavailable URLs | Blank reference passes | Subtests with error, skip or no run |",
              "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for b in reversed(engines):
        blank = f"{total[b+'_blank']:,}" if b!="chrome" else "Unknown"
        lines.append(f"| {names[b]} | {total[b+'_timeouts']:,} | {total[b+'_errors']:,} | {total[b+'_unavailable']:,} | {blank} | {total[b+'_suberrors']:,} |")
    if "aamtest" in groups:
        lines += ["","An accessibility fixture that cannot locate a platform application contributes no passes. A setup error alone does not test a role or property mapping."]
    lines += ["","[Every URL and outcome](urls.csv.gz) · [Build hashes and group totals](comparison.json)",""]
    return "\n".join(lines)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--lab",required=True,type=Path)
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--blood",choices=sorted(BLOOD_RELEASES),default="0.1.12")
    p.add_argument("--candidate",help="Crowser version. Omit for a control-only report.")
    p.add_argument("--groups",nargs="+",choices=KINDS,default=KINDS)
    p.add_argument("--check",action="store_true")
    p.add_argument("--require-lead",action="store_true")
    p.add_argument("--require-coverage",action="store_true")
    args = p.parse_args()
    versions = {"chrome":"159.0.8154.112","blood":args.blood}
    if args.candidate:
        versions["crowser"] = args.candidate
    groups = set(args.groups)
    report,table = compare(args.lab,versions,groups)
    text = render(report)
    folder = args.output
    json_file,archive,md = folder/"comparison.json",folder/"urls.csv.gz",folder/"README.md"
    if args.check:
        if (json.loads(json_file.read_bytes())!=report or gzip.decompress(archive.read_bytes())!=table
                or md.read_text(encoding="utf-8")!=text):
            raise ValueError("Different comparison")
    else:
        folder.mkdir(exist_ok=True,parents=True)
        json_file.write_bytes((json.dumps(report,indent=2,sort_keys=True)+"\n").encode())
        archive.write_bytes(gzip.compress(table,compresslevel=6,mtime=0))
        md.write_bytes(text.encode())
    if args.require_lead or args.require_coverage:
        if not args.candidate or groups!=set(KINDS):
            raise SystemExit("Require both controls and the entire suite")
        total = report["total"]
        if args.require_coverage and total["either_only"]:
            raise SystemExit(f"Missed {total['either_only']} URLs passed by a control")
        if args.require_lead:
            for b in ("blood","chrome"):
                if total["crowser"]<=total[b] or total["crowser_passes_on_set"]<=total[b+"_passes_on_set"]:
                    raise SystemExit(f"No overall lead against {b} on both complete URLs and named subtests")


if __name__=="__main__":
    main()
