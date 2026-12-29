"""Verify retained and peak RSS measurements on the same browser workloads."""
from argparse import ArgumentParser
from statistics import median

from report import ROOT, digest, read, result_check

BASELINE = "0.3.1"
LISTS = ("mount", "template")
APPS = ("react", "preact", "vue", "svelte")
OPS = ["update", "move", "filter", "restore"]


def memory(row):
    if (any(type(row.get(k)) is not int or row[k] <= 0 for k in ("rss", "peak", "anon"))
            or row["anon"] > row["rss"] or row["rss"] > row["peak"]):
        raise ValueError("Invalid process memory data")


def load(version):
    folder = ROOT / version
    results = read(folder / "memory.json")
    interactions = result_check(folder / "interactions.json")
    frameworks = read(folder / "frameworks.json")
    if interactions["browsers"]["crowser"]["product"] != "Crowser/" + version:
        raise ValueError("Unexpected Crowser version")
    return validate(results, interactions, frameworks, "crowser")


def validate(results, interactions, frameworks, engine):
    identity = interactions["browsers"][engine]
    if not results["browser"] == frameworks["browsers"][engine] == identity:
        raise ValueError("Browser differs between trials")
    if results["runs"] != 3 or results["units"] != "KiB":
        raise ValueError("Expected three runs per case in KiB")
    for field in ("cpu", "node", "arch"):
        if results[field] != interactions[field]:
            raise ValueError("Mismatched host or driver " + field)
    if results["sources"] != {k: digest(ROOT / (k + ".mjs")) for k in ("memory", "workloads", "transport")}:
        raise ValueError("Changed driver")
    if results["manifest"] != frameworks["manifest"]:
        raise ValueError("Changed framework manifest")
    for case in interactions["jobs"]:
        if case["id"] in LISTS and results["pages"]["/" + case["id"]] != case["fixture"]:
            raise ValueError("Different page " + case["id"])
    for item in frameworks["manifest"]["entries"]:
        for file, field in [("index.html", "html"), ("app.js", "script")]:
            if results["pages"]["/" + item["id"] + "/" + file] != item[field]:
                raise ValueError("Different application " + item["id"])
    names = LISTS + APPS
    expected = [(i, names[(i + k) % len(names)]) for i in range(3) for k in range(len(names))]
    if [(row["trial"], row["kind"]) for row in results["trials"]] != expected:
        raise ValueError("Missing or reordered trial")
    for trial in results["trials"]:
        kind = trial["kind"]
        steps = [(op, 3001 + trial["trial"] * 977 + step * 73)
                 for step in range(96 if kind in LISTS else 8)
                 for op in ([kind] if kind in LISTS else OPS)]
        if [(r["op"], r["seed"]) for r in trial["samples"]] != steps:
            raise ValueError("Missing or changed operation")
        for row in trial["samples"]:
            if type(row["ns"]) is not int or row["ns"] <= 0:
                raise ValueError("Invalid time sample")
        previous = 0
        for row in [trial["empty"], trial["loaded"], *trial["samples"], trial["navigated"], trial["disposed"]]:
            memory(row)
            if row["peak"] < previous:
                raise ValueError("Decreasing process high-water mark")
            previous = row["peak"]
    return results


def stats(data, kind):
    trials = [trial for trial in data["trials"] if trial["kind"] == kind]
    keys = ("loaded", "last", "peak", "anon", "navigated", "closed", "growth")
    def sample(t):
        last = t["samples"][-1]
        return [t["loaded"]["rss"], last["rss"], last["peak"], last["anon"],
                t["navigated"]["rss"], t["disposed"]["rss"], last["rss"] - t["loaded"]["rss"]]
    return dict(zip(keys, (median(group) / 1024 for group in zip(*(sample(t) for t in trials)))))


def render(version):
    data = load(version)
    baseline = load(BASELINE) if version != BASELINE else data
    for k in ("sources", "runs", "cpu", "node", "arch", "manifest", "pages"):
        if data[k] != baseline[k]:
            raise ValueError("Changed benchmark " + k)
    lines = [f"# Browser memory in Crowser {version}", "",
             "Each row shows medians from three separate Linux x64 browser processes. "
             "The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles "
             "through a production framework bundle. The driver checks geometry and the full row set after every operation.", "",
             "All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. "
             "Last and anonymous are measured after the final check, before navigating to a blank local page. "
             "Closed is process RSS 150 ms after disposing the browser context.", "",
             "| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for kind in LISTS + APPS:
        row = stats(data, kind)
        lines.append(f"| {kind} | " + " | ".join(f"{v:.2f}" for v in row.values()) + " |")
    if version != BASELINE:
        lines += ["", f"## Change from [{BASELINE}](../{BASELINE}/MEMORY.md)", "",
                  "Positive savings mean lower RSS in the new build. The runs are descriptive and can vary "
                  "with allocator reuse, garbage collection, page faults and host load.", "",
                  "| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |",
                  "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
        for kind in LISTS + APPS:
            old, new = stats(baseline, kind), stats(data, kind)
            a, b, c, d = old["last"], new["last"], old["peak"], new["peak"]
            lines.append(f"| {kind} | {a:.2f} | {b:.2f} | {(1-b/a):+.1%} | {c:.2f} | {d:.2f} | {(1-d/c):+.1%} |")
    lines += ["", "The Node driver and fixture server are outside the measured process. "
              "RSS includes mapped code, shared pages and allocator reserves. "
              "Growth while open is the median of each run’s last RSS minus loaded RSS. "
              "No collection was forced. These results alone cannot establish a leak. "
              "For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).", "",
              "[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    parser = ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if not args.version.startswith("0.") or "/" in args.version or "\\" in args.version:
        parser.error("Supply a version")
    text = render(args.version)
    dest = ROOT / args.version / "MEMORY.md"
    if args.check:
        if dest.read_text(encoding="utf8") != text:
            raise SystemExit("Recorded memory results differ")
    else:
        dest.write_bytes(text.encode("utf8"))
    print(text, end="")
