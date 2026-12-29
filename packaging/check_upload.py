"""Compare GitHub's upload digests to a verified release directory."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def check(directory, version, revision, draft):
    tag = "v" + version
    fields = "tagName,isDraft,isPrerelease,targetCommitish,assets"
    release = json.loads(subprocess.check_output(
        ["gh", "release", "view", tag, "--json", fields]
    ))
    if release["isPrerelease"] != ("-" in version):
        raise ValueError("Release channel differs from the version identifier")
    if (release["tagName"], release["targetCommitish"], release["isDraft"]) != (tag, revision, draft):
        raise ValueError("Unexpected tag, source or publication status")
    files = [p for p in directory.rglob("*") if p.name.endswith((".tar.gz", ".zip"))]
    manifest = directory / "SHA256SUMS"
    expected = dict((name, digest) for digest, name in
                    (line.split() for line in manifest.read_text().splitlines()))
    if len(expected) != 10 or {p.name for p in files} != set(expected) or len(files) != 10:
        raise ValueError("The checksums must identify all ten archives")
    expected[manifest.name] = hashlib.sha256(manifest.read_bytes()).hexdigest()
    remote = {asset["name"]: asset for asset in release["assets"]}
    if set(remote) != set(expected) or len(release["assets"]) != len(remote):
        raise ValueError("Unexpected asset names on GitHub")
    for path in [manifest, *files]:
        asset = remote[path.name]
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        if (asset["state"] != "uploaded" or asset["size"] != path.stat().st_size
                or expected[path.name] != digest or asset["digest"] != "sha256:" + digest):
            raise ValueError("Asset mismatch for " + path.name)
        print("Verified", path.name, asset["size"])
    if not draft:
        ref = "refs/tags/" + tag
        output = subprocess.check_output(["git", "ls-remote", "--refs", "origin", ref], text=True)
        if output.split() != [revision, ref]:
            raise ValueError("Release tag does not point to the build commit")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("revision")
    parser.add_argument("--version", default="0.3.1")
    parser.add_argument("--draft", action="store_true")
    args = parser.parse_args()
    check(args.directory, args.version, args.revision, args.draft)
