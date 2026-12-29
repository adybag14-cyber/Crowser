"""Validate long-lived page measurements against the ranked input and binary hashes."""
from argparse import ArgumentParser
import hashlib
import json
from pathlib import Path
from statistics import mean, median

ROOT = Path(__file__).resolve().parent


def read_run(version, kind):
    trial = json.loads((ROOT / version / "interactions.json").read_bytes())
    path = ROOT / version / ("replace-" + kind + ".json")
    run = json.loads(path.read_bytes())
    fixture = next(job for job in trial["jobs"] if job["id"] == kind)["fixture"]
    if (run["kind"] != kind or run["runs"] != 48 or run["html"] != fixture
            or run["browser"] != trial["browsers"]["crowser"] or run["node"] != trial["node"]):
        raise ValueError("Unexpected input or binary in " + str(path))
    for name in ("transport", "workloads", "replacement"):
        digest = hashlib.sha256((ROOT / (name + ".mjs")).read_bytes()).hexdigest()
        if run["sources"][name] != digest:
            raise ValueError("Changed replacement driver")
    samples = run["rows"]
    if (not run["initialKiB"] > 0 or [s["seed"] for s in samples] != [3001+i*73 for i in range(48)]
            or any(min(s["ns"],s["rssKiB"]) <= 0 for s in samples)):
        raise ValueError("Missing or invalid samples in " + str(path))
    return run


def render(version):
    lines = [
        f"# Replacing a list in a long-lived Crowser {version} page", "",
        "Each row follows a new process through 48 complete replacements of a 1,000-row list in one tab. "
        "Layout dimensions and all 1,000 rows were checked after every replacement.", "",
        "| Path | Initial MiB | Last MiB | Peak sampled MiB | Growth MiB | First four ms | All 48 ms | Last four ms |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind, title in [("template","HTML template"),("mount","DOM operations")]:
        run = read_run(version,kind)
        start = run["initialKiB"]/1024
        rss = [s["rssKiB"]/1024 for s in run["rows"]]
        times = [s["ns"]/1e6 for s in run["rows"]]
        lines.append(f"| [{title}](replace-{kind}.json) | {start:.1f} | {rss[-1]:.1f} | {max([start]+rss):.1f} | "
                     f"{rss[-1]-start:+.1f} | {mean(times[:4]):.2f} | {median(times):.2f} | {mean(times[-4:]):.2f} |")
    lines.extend([
        "", "Initial memory is measured after navigation. Each later sample reads the browser process’s Linux resident "
        "set after verifying the rows. It includes allocator capacity and any live or collectable objects. "
        "Growth by itself does not establish a leak. No collection was forced.", "",
        "The first and last groups show arithmetic means. The full run shows its median. Each elapsed time includes the "
        "local DevTools request, JavaScript, the layout read and the reply. Row verification is outside the timer. "
        "This single-process diagnostic has no cross-browser ranking. The [balanced timing trial](README.md) "
        "creates fresh contexts every 12 measurements.", "",
        "[Driver](../replacement.mjs) · [Report checker](../replacement_report.py) · [Lab instructions](../README.md)", "",
    ])
    return "\n".join(lines)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("--check",action="store_true")
    args = parser.parse_args()
    report = render(args.version)
    file = ROOT / args.version / "REPLACEMENT.md"
    if args.check:
        if file.read_text(encoding="utf8") != report:
            raise ValueError("Stale replacement report")
    else:
        file.write_bytes(report.encode("utf8"))
    print("\n".join(report.splitlines()[6:8]))
