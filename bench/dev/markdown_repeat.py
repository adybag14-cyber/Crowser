"""Repeat the sole inconclusive CLI job in the 0.3.0 native comparison once."""
import argparse
import datetime
import json
from pathlib import Path
import platform
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from compare import JOBS, cli, digest, measure, summarize


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binaries", nargs=2, type=Path, metavar=("BLOOD", "CROWSER"))
    args = p.parse_args()
    base = json.loads((HERE / "0.3.0-repeat.json").read_text())
    meta = json.loads((HERE.parent / "wpt" / "0.3.0" / "summary.json").read_text())
    if base["runs"] != 1000 or base["binaries"][1]["sha256"] != meta["crowser_sha256"]:
        raise ValueError("Expected the release repeat")
    job, = [j for j in base["jobs"] if j["winner"] == "Unclear"]
    name, command, inputs = next(v for v in JOBS if v[0] == job["name"])
    if command != "markdown" or job["mode"] != "CLI":
        raise ValueError("This follow-up is only for the 100-paragraph CLI Markdown case")
    path = HERE / "0.3.0-markdown.json"
    if args.binaries:
        if path.exists():
            p.error("Use a clean result directory to run a new trial")
        binaries = [b.resolve() for b in args.binaries]
        if any(digest(b.read_bytes()) != info["sha256"] for b, info in zip(binaries, base["binaries"])):
            raise ValueError("Binary mismatch")
        settings = argparse.Namespace(warmup=4, runs=5000)
        output = {**vars(settings), "utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
                  "platform": platform.platform(), "binaries": base["binaries"],
                  "sample_order": ["blood", "crowser"]}
        output["job"] = measure(name, command, inputs, "CLI",
                                [cli(b, command, inputs) for b in binaries], settings)
        with path.open("x", encoding="utf8") as f:
            json.dump(output, f, separators=(",", ":"))
            f.write("\n")
    trial = json.loads(path.read_text())
    row = trial["job"]
    if trial["binaries"] != base["binaries"] or trial["sample_order"] != ["blood", "crowser"]:
        raise ValueError("Executable identity or order changed")
    if any(job[k] != row[k] for k in ("name", "command", "mode", "check", "canonical_sha256")):
        raise ValueError("Workload or output changed")
    samples = row["samples_ns"]
    if (trial["warmup"], trial["runs"], len(samples)) != (4, 5000, 5000) or any(
        len(pair) != 2 or any(type(v) is not int or v <= 0 for v in pair) for pair in samples
    ):
        raise ValueError("Bad sample")
    summary = summarize(samples)
    if any(row[k] != value for k, value in summary.items()):
        raise ValueError("Timing summary changed")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
