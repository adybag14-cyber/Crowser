"""Compare the distributed Linux x64 musl executable on every release WPT ID."""
import argparse
import collections
import csv
import gzip
import io
import json
from pathlib import Path

from compare import LABELS, ROOT, read
from progress import validate_controls
from recheck import PASS, SUFFIXES, count_cases, digest
from report import load, status

FIELDS = ["kind", "id", "musl", "musl_passed", "musl_total"]


def collect(lab, binary, prefix, package, meta):
    if digest(lab / binary) != package["binary_sha256"]:
        raise ValueError("Executable does not match the release archive")
    if digest(lab / "list.json") != meta["selection_sha256"]:
        raise ValueError("Different selection")
    selected = json.loads((lab / "list.json").read_text(encoding="utf8"))["tests"]
    content = io.StringIO()
    writer = csv.writer(content, lineterminator="\n")
    writer.writerow(FIELDS)
    for kind in LABELS:
        ids = {t["id"]: t for t in selected if t["kind"] == kind}
        records = load(lab / "results" / f"{prefix}-{SUFFIXES[kind]}.jsonl", ids)
        for key, obj in sorted(records.items()):
            writer.writerow([kind, key, status(obj), obj.get("passed", ""), obj.get("total", "")])
    buffer = io.BytesIO()
    with gzip.GzipFile(fileobj=buffer, mode="wb", mtime=0) as f:
        f.write(content.getvalue().encode())
    return buffer.getvalue()


def summarize(raw, reference):
    compared = collections.defaultdict(collections.Counter)
    seen = set()
    reader = csv.DictReader(io.StringIO(gzip.decompress(raw).decode("utf8"), newline=""))
    if reader.fieldnames != FIELDS:
        raise ValueError("Wrong file columns")
    for row in reader:
        key = row["kind"], row["id"]
        if key not in reference or key in seen:
            raise ValueError(f"Unexpected or duplicate row {key}")
        seen.add(key)
        status = row["musl"]
        if status not in PASS | {"fail", "timeout", "error"}:
            raise ValueError(f"Unexpected status {status}")
        ok = status in PASS
        if key[0] == "testharness":
            passed, total = row["musl_passed"], row["musl_total"]
            if bool(total) != bool(passed) or (total and not 0 <= int(passed) <= int(total)):
                raise ValueError("Inconsistent functional subtest counts")
            if ok and (not total or int(total) == 0 or passed != total):
                raise ValueError(f"Incorrect functional pass for {key}")
        other = reference[key]
        one = compared[key[0]]
        native = other["crowser"] in PASS
        one["files"] += 1
        one["native"] += native
        one["musl"] += ok
        one["blood"] += other["blood"] in PASS
        one["chrome"] += other["chromium"] in PASS
        one["missed"] += not ok and other["chromium"] in PASS
        one["missed_blood"] += not ok and other["blood"] in PASS
        one["only_native"] += native and not ok
        one["only_musl"] += ok and not native
        one["blank"] += status == "pass-blank"
        one["errors"] += status == "error"
        one["timeouts"] += status == "timeout"
    if seen != reference.keys():
        raise ValueError("Missing release files")
    return compared


def render(package, counts):
    ver = package["version"]
    build = f"crowser-{ver}-linux-musl-x64.tar.gz"
    url = f"https://github.com/adybag14-cyber/Crowser/releases/download/v{ver}/{build}"
    lines = [
        f"# WPT on the Crowser {ver} Linux musl x64 download", "",
        f"The [static Linux release]({url}) ran all 50,743 selected files separately from the "
        "[CPU-native executable](README.md). Each row uses the same [fresh Blood and Chrome controls](RECHECK.md) "
        "as the main release comparison. No outcome from this run replaces one from the native run.", "",
        "| Group | Files | Native CPU | musl download | Blood 0.1.1 | Chrome 151 | Chrome passes missed by musl |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for k, label in LABELS.items():
        row = counts[k]
        lines.append(f"| {label} | {row['files']:,} | {row['native']:,} | {row['musl']:,} | "
                     f"{row['blood']:,} | {row['chrome']:,} | {row['missed']:,} |")
    lines += [
        "", "## Changes on matching files", "",
        "| Group | Native only | musl only | musl timeouts | musl errors | musl white matches |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for k, label in LABELS.items():
        row = counts[k]
        lines.append(f"| {label} | {row['only_native']:,} | {row['only_musl']:,} | "
                     f"{row['timeouts']:,} | {row['errors']:,} | {row['blank']:,} |")
    lines += [
        "", "Both executables ran on Linux x64 with the same 800 × 600 viewport, manifest, test servers, "
        "worker counts and time limits. The runs differ in compiler patch version, CPU target, C library "
        "and scheduling. Those differences cannot be disentangled from this comparison. "
        "White matches count toward the visual total. Crash checks measure completion within the time limit.", "",
        "## Follow-up on the SVG filter case", "",
        "The package missed [fecomponenttransfer-tablevalues-crash.html]"
        "(https://github.com/web-platform-tests/wpt/blob/38815ba225aac5315b7a87d3f9e300f48053e2e7/css/filter-effects/crashtests/fecomponenttransfer-tablevalues-crash.html) "
        "both in the full run and on a one-worker repeat. The runner reported command errors at 9.009 s and 9.026 s. "
        "With the original HTML supplied directly, the same 1 GiB address-space limit and a longer external "
        "deadline, the native CPU executable returned a PNG. The musl executable aborted with an allocation failure. "
        "A separate direct musl run with a 2 GiB address-space limit completed. This change in conditions does not "
        "count toward the package score. The address-space limit includes reserved mappings and differs from RSS.", "",
        "## Verified input", "",
        f"- Source `{package['source']}`",
        f"- Archive SHA-256 `{package['archive_sha256']}`",
        f"- Executable SHA-256 `{package['binary_sha256']}`", "",
        "[Per-file results](musl.csv.gz) · [Package records](../../dev/0.3.0-downloads.json) · "
        "[Timings](../../dev/0.3.0-portable.md) · [Reproduction](../../../tests/wpt/README.md#linux-musl-download)", "",
    ]
    return "\n".join(lines)


def package_report(package, groups, control):
    """Report the download alone. The reference supplies control outcomes only."""
    v = package["version"]
    lines = [
        f"# Crowser {v} Linux musl x64 release checks", "",
        f"The [portable package](https://github.com/adybag14-cyber/Crowser/releases/download/v{v}/crowser-{v}-linux-musl-x64.tar.gz) "
        "ran all 50,743 selected WPT files. The "
        f"[repeated controls](../{control}/RECHECK.md) supply Blood and Chrome results for the same IDs. "
        "All Crowser numbers in this table come from the packaged executable.", "",
        "| Group | Files | Crowser package | Blood 0.1.1 | Chrome 151 | Missed vs Blood | Missed vs Chrome |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind, label in LABELS.items():
        row = groups[kind]
        fields = [row[key] for key in ("files", "musl", "blood", "chrome", "missed_blood", "missed")]
        lines.append(f"| {label} | " + " | ".join(f"{n:,}" for n in fields) + " |")
    lines += ["", "| Group | White passes | Timeouts | Errors |", "| --- | ---: | ---: | ---: |"]
    for kind, label in LABELS.items():
        row = groups[kind]
        lines.append(f"| {label} | {row['blank']:,} | {row['timeouts']:,} | {row['errors']:,} |")
    lines += [
        "", "A miss means that the reference passed a file and the package did not. "
        "Visual matches include all-white images. Crash checks require a capture within the original limits. "
        "The isolated Linux x64 lab uses an 800 × 600 viewport. File errors and timeouts stay in the denominators. "
        "The native CPU build is measured separately.", "",
        "## Verified input", "",
        f"- Source `{package['source']}`",
        f"- Archive SHA-256 `{package['archive_sha256']}`",
        f"- Executable SHA-256 `{package['binary_sha256']}`", "",
        f"[Per-file results](musl.csv.gz) · [Package records](../../dev/{v}-downloads.json) · "
        "[Reproduction](../../../tests/wpt/README.md#linux-musl-download)", "",
    ]
    return "\n".join(lines)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--version", choices=("0.3.0", "0.3.1"), default="0.3.0")
    p.add_argument("--binary", default="independent301musl")
    p.add_argument("--prefix", default="ind301musl")
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--lab", type=Path)
    mode.add_argument("--check", action="store_true")
    args = p.parse_args()
    version = args.version
    folder = ROOT / version
    packages = json.loads((ROOT.parent / "dev" / f"{version}-downloads.json").read_text())
    package = packages["linux-musl-x64"]
    control = "0.3.1-dev.16" if version == "0.3.1" else version
    current = read(control)
    old = read("blood-0.1.1")
    validate_controls(old, current)
    revision = ("bd005ab2f24b6c761b5279341513ce72752b49a9"
                if version == "0.3.1" else current[0]["revision"])
    if (package["source"] != revision or package["version"] != version
            or package["target"] != "x86_64-unknown-linux-musl"):
        raise ValueError("Wrong release package")
    with gzip.open(ROOT / control / "recheck.csv.gz", "rt", encoding="utf8", newline="") as f:
        controls = list(csv.DictReader(f))
    count_cases(controls, current[1], old[1])
    reference = {(r["kind"], r["id"]): r for r in controls}
    rows = folder / "musl.csv.gz"
    target = folder / "MUSL.md"
    data = (rows.read_bytes() if args.check else
            collect(args.lab, args.binary, args.prefix, package, current[0]))
    counts = summarize(data, reference)
    text = (render(package, counts) if version == "0.3.0"
            else package_report(package, counts, control))
    if args.check:
        if text != target.read_text(encoding="utf8"):
            raise ValueError("Package comparison differs")
    else:
        rows.write_bytes(data)
        target.write_bytes(text.encode("utf8"))
    print("\n".join(text.splitlines()[:17]))


if __name__ == "__main__":
    main()
