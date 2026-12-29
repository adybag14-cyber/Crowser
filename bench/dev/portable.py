"""Bind paired Linux timings to the two verified GitHub downloads."""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path
import tarfile

from report import verify

ROOT = Path(__file__).resolve().parent
TARGETS = {
    "linux-x64": ("glibc", "x86_64-unknown-linux-gnu"),
    "linux-musl-x64": ("musl", "x86_64-unknown-linux-musl"),
}


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def inspect_downloads(folder, version, revision):
    """Read the two known members without extracting any archive paths."""
    checksums = (folder / "SHA256SUMS").read_text(encoding="ascii").splitlines()
    result = {}
    for platform, (_, target) in TARGETS.items():
        stem = f"crowser-{version}-{platform}"
        archive, = folder.rglob(stem + ".tar.gz")
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        if checksums.count(f"{digest}  {archive.name}") != 1:
            raise ValueError(f"Archive not in SHA256SUMS: {archive.name}")
        with tarfile.open(archive, "r:gz") as package:
            info = json.load(package.extractfile(stem + "/BUILD.json"))
            binary = package.extractfile(stem + "/crowser").read()
        expected = dict(platform=platform, target=target, version=version, source=revision,
                        binary_sha256=hashlib.sha256(binary).hexdigest())
        if any(info[k] != v for k, v in expected.items()):
            raise ValueError(f"Build identity mismatch for {platform}")
        if not info["rustflags"] or "target-cpu=native" in info["rustflags"]:
            raise ValueError(f"Unexpected CPU flags for {platform}")
        result[platform] = {**expected, "archive_sha256": digest, "bytes": len(binary),
                            "rustc": info["rustc"], "rustflags": info["rustflags"]}
    return result


def render(version, revision, packages):
    reference = read_json(ROOT.parent / "replication.json")
    lines = [
        f"# Crowser {version} on Linux x64 using the release downloads", "",
        f"These are the binaries distributed in [v{version}](https://github.com/adybag14-cyber/Crowser/releases/tag/v{version}) "
        f"from [source {revision[:7]}](https://github.com/adybag14-cyber/Crowser/tree/{revision}). "
        f"The [native build]({version}-repeat.md) targets the local CPU and has its own results.", "",
        "| Package | Faster than Blood | Slower | Inconclusive |", "| --- | ---: | ---: | ---: |",
    ]
    details = []
    cpu = None
    if set(packages) != set(TARGETS):
        raise ValueError("Unexpected platform list")
    for platform, (libc, target) in TARGETS.items():
        label = f"{version}-{platform}"
        run = read_json(ROOT / f"{label}.json")
        verify(run, reference)
        package = packages[platform]
        binary = run["binaries"][1]
        if (package["source"], package["platform"], package["version"], package["target"]) != (
            revision, platform, version, target
        ) or "target-cpu=native" in package["rustflags"] or not package["rustflags"]:
            raise ValueError(f"Incorrect release identity for {platform}")
        if (binary["name"], binary["sha256"], binary["bytes"]) != (
            f"crowser {version}", package["binary_sha256"], package["bytes"]
        ):
            raise ValueError(f"Timing binary differs from {platform} download")
        if (run["runs"], run["warmup"]) != (100, 4) or cpu not in (None, run["cpu"]):
            raise ValueError("Expected 100 pairs and four warmups on the same CPU")
        cpu = run["cpu"]
        counts = Counter(job["winner"] for job in run["jobs"])
        if counts["Different output"] != 2:
            raise ValueError("Two PDF jobs must be kept separate")
        lines.append(f"| {libc} | {counts['Crowser']} | {counts['Blood']} | {counts['Unclear']} |")
        details.extend([
            f"## Linux x64 with {libc}", "",
            f"[Raw samples]({label}.json) · Archive SHA-256 `{package['archive_sha256']}`", "",
            "| Mode | Job | Blood ms | Crowser ms | Blood / Crowser | 95% interval | Result |",
            "| --- | --- | ---: | ---: | ---: | ---: | --- |",
        ])
        for job in run["jobs"]:
            lo, hi = job["ci95"]
            details.append(f"| {job['mode']} | {job['name']} | {job['blood_ms']:.3f} | "
                           f"{job['crowser_ms']:.3f} | {job['ratio']:.3f} | "
                           f"{lo:.3f} to {hi:.3f} | {job['winner']} |")
        details.append("")
    lines.extend([
        "", f"Each trial ran on {cpu}. The [driver](../compare.py) used four warmups and 100 timed pairs per job, "
        "alternating the first browser. CLI times include startup. The HTTP jobs reuse a local server and connection. "
        "Both trials compare against Blood 0.1.1, so each has its own Blood samples.", "",
        "The two trials share an isolated Linux environment with glibc 2.35 for the dynamically linked "
        "executables. The musl executable is static. Differences from the native run include the runtime "
        "libraries, toolchain, CPU flags and timing window. These comparisons do not isolate the effect "
        "of a single compiler flag.", "",
        "The tables show medians. The ratio divides Blood’s median by Crowser’s. A paired bootstrap interval "
        "entirely above one favors Crowser. The 24 comparable cases match their normalized outputs. The two "
        "PDF jobs check structure only and stay outside the win counts.", "",
        f"[Package identities]({version}-downloads.json) · [Report generator](portable.py)", "",
    ])
    return "\n".join(lines + details)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("--archives", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if not args.check and not args.archives:
        p.error("Specify --archives to generate the report or --check to verify the saved data")
    version = args.version
    revision = read_json(ROOT.parent / "wpt" / version / "summary.json")["revision"]
    manifest = ROOT / f"{version}-downloads.json"
    report = ROOT / f"{version}-portable.md"
    packages = (inspect_downloads(args.archives, version, revision)
                if args.archives else read_json(manifest))
    text = render(version, revision, packages)
    if args.check:
        if packages != read_json(manifest) or text != report.read_text(encoding="utf-8"):
            raise ValueError("Published data and report differ")
    else:
        manifest.write_bytes((json.dumps(packages, indent=2) + "\n").encode())
        report.write_bytes(text.encode())
    print("\n".join(text.splitlines()[4:8]))


if __name__ == "__main__":
    main()
