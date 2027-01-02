"""Compare two releases under the same extended fixture keep-alive period."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path

from framework_report import load
from memory_report import APPS, LISTS, validate
from report import ROOT, digest, read, result_check
from tree_memory import generate, values, verify_samples


def driver():
    source = generate()
    marker = b"await once(server.listen("
    if source.count(marker) != 1:
        raise ValueError("Unexpected listener")
    return source.replace(marker, b"server.keepAliveTimeout=60000;\n" + marker)


def verified(version):
    folder = (ROOT / version / "current").resolve()
    data = read(folder / "crowser-keepalive.json")
    interactions = result_check(folder / "interactions.json")
    if (data["driver"] != sha256(driver()).hexdigest() or data["engine"] != "crowser"
            or data["sampler"] != digest(ROOT / "process_tree.mjs")
            or data["browser"]["product"] != "Crowser/" + version):
        raise ValueError("Unexpected sampler, executable or driver")
    validate(data, interactions, load(folder), "crowser")
    return verify_samples(data)


def render(before, after):
    old, new = (verified(v) for v in (before, after))
    if any(old[k] != new[k] for k in ("cpu", "arch", "node", "pages", "manifest", "sources", "driver", "sampler")):
        raise ValueError("Expected the same workload")
    lines = [f"# Memory on {before} and {after}", "",
             "The original driver stopped twice on navigation away from Preact in 0.3.3. "
             "The browser tried to reuse a connection that the server had closed during JavaScript work. "
             "The [reproduction](../idle-navigation.mjs) exercises that behavior separately.", "",
             "For this additional comparison only, the local fixture server kept connections open for "
             "60 seconds for both builds. All operations, row checks, geometry and sampling points stayed the same. "
             "The [three-browser test](current/PROCESS-MEMORY.md) uses the original server settings.", "",
             "Each number is median process-tree proportional set size in MiB across three fresh browser processes. "
             "Last is the sample after 96 list replacements or eight cycles of four framework operations. "
             "Peak is the largest observed sample through the final operation in each process. Shorter spikes may be missed.", "",
             f"| Task | {before} last | {after} last | Change | {before} peak | {after} peak | {before} closed | {after} closed |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for kind in LISTS + APPS:
        a, b = (values(data, kind) for data in (old, new))
        lines.append(f"| {kind} | {a[2]:.2f} | {b[2]:.2f} | {(b[2]/a[2]-1)*100:+.1f}% | "
                     f"{a[3]:.2f} | {b[3]:.2f} | {a[4]:.2f} | {b[4]:.2f} |")
    lines += ["", f"[{before} samples](../{before}/current/crowser-keepalive.json) · "
              f"[{after} samples](current/crowser-keepalive.json) · [Driver](../memory_pair.py)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = ArgumentParser(description=__doc__)
    p.add_argument("--generate", type=Path)
    p.add_argument("--before")
    p.add_argument("--after")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if args.generate:
        with args.generate.open("xb") as output:
            output.write(driver())
    else:
        if any(not v or Path(v).name != v or not v.startswith("0.") for v in (args.before, args.after)):
            p.error("Expected two version labels")
        text = render(args.before, args.after)
        path = ROOT / args.after / "MEMORY.md"
        if args.check:
            if text != path.read_text(encoding="utf8"):
                raise ValueError("Memory comparison differs")
        else:
            path.write_bytes(text.encode())
        print("\n".join(text.splitlines()[-8:-2]))
