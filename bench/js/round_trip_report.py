"""Validate the repeated-operation diagnostic independently of the timing trial."""
import argparse
import hashlib
import json
import math
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parent
JOBS = ("template", "mount", "patch", "layout", "events", "query", "models", "json")


def render(version):
    folder = ROOT / version
    test = json.loads((folder / "round-trips.json").read_bytes())
    trial = json.loads((folder / "interactions.json").read_bytes())
    digest = hashlib.sha256((ROOT / "round_trips.mjs").read_bytes()).hexdigest()
    if test["browser"] != trial["browsers"]["crowser"] or test["driver"] != digest:
        raise ValueError("Unexpected executable, flags or driver")
    if tuple(test["jobs"]) != JOBS or (test["series"], test["count"], test["start"]) != (6, 12, 1001):
        raise ValueError("Unexpected inputs")
    fixtures = {job["id"]: job["fixture"] for job in trial["jobs"]}
    lines = [
        "# Controller round trips in " + version, "",
        "Each number is the median of six series. A series uses a fresh tab, two warmups and "
        "12 measured interactions. The driver divides the measured duration by 12. All times "
        "are milliseconds per operation. It checks the returned results in all modes.", "",
        "| Work | Separate, checked after each | Separate | Batch | Separate minus batch |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for i, name in enumerate(JOBS):
        job = test["jobs"][name]
        if job["fixture"] != fixtures[name]:
            raise ValueError("Changed input for " + name)
        modes = ["separate", "batch"]
        if i < 4:
            modes.insert(0, "checked")
        points = job["points"]
        if set(points) != set(modes):
            raise ValueError("Missing mode for " + name)
        for values in points.values():
            if len(values) != 6 or not all(math.isfinite(n) and n > 0 for n in values):
                raise ValueError("Incomplete samples for " + name)
        display = {key: median(value) for key, value in points.items()}
        checked = f'{display["checked"]:.3f}' if i < 4 else "—"
        single, batch = display["separate"], display["batch"]
        lines.append(f"| {name} | {checked} | {single:.3f} | {batch:.3f} | {single - batch:+.3f} |")
    lines += [
        "", "The checked mode reads every row after each request outside the timer. The separate and batch "
        "modes read all rows only at the end of a series. Each batch returns the results of all 12 operations "
        "in one reply. Non-list jobs have no row verification mode.",
        "", "The difference includes transport, evaluation, result serialization, event-loop work and collection "
        "between requests. It cannot isolate any single cost. Use the [three-browser trial](README.md) for "
        "comparative performance.", "", "[Samples](round-trips.json) · [Method](../README.md#controller-round-trips)", "",
    ]
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if Path(args.version).name != args.version or not args.version.startswith("0."):
        parser.error("Use a version label")
    dest = ROOT / args.version / "ROUND-TRIPS.md"
    text = render(args.version)
    if args.check:
        if dest.read_text(encoding="utf8") != text:
            raise ValueError("Stale report")
    else:
        dest.write_bytes(text.encode())
    print(text)
