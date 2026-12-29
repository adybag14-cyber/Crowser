"""Summarize self samples of local framework runs. No speed ranking."""
from argparse import ArgumentParser
from collections import Counter
from hashlib import sha256
from pathlib import Path
import json
import re

ROOT = Path(__file__).resolve().parent
WORK = [("preact", "move", 7), ("react", "update", 8),
        ("vue", "move", 12), ("svelte", "filter", 48)]
CATEGORIES = ["VM run", "Properties", "Other VM", "GC", "Web", "Rendering", "Other"]


def category(symbol):
    name = symbol.lstrip("<")
    if name.startswith("boa_engine::context::Context>::run"):
        return "VM run"
    if name.startswith(("boa_engine::vm::opcode::get::property", "boa_engine::vm::opcode::set::property",
                        "boa_engine::vm::opcode::handle_get_property", "boa_engine::vm::opcode::handle_set_property",
                        "boa_engine::vm::inline_cache")):
        return "Properties"
    if name.startswith(("boa_engine::", "boa_parser::", "boa_ast::", "boa_string::")):
        return "Other VM"
    if name.startswith("boa_gc::"):
        return "GC"
    if name.startswith(("catpaw_web::", "catpaw_bindings_boa::", "catpaw_dom::")):
        return "Web"
    if name.startswith(("catpaw_style::", "catpaw_layout::", "catpaw_paint::", "style::", "taffy::", "parley::")):
        return "Rendering"
    return "Other"


def extract(lab, n):
    results = []
    for app, op, loops in WORK:
        stem = f"details{n}{app}{op}"
        log = (lab / (stem + ".log")).read_text()
        expected = int(re.search(r"\((\d+) samples\)", log)[1])
        if f"{app} {op} {loops} [" not in log:
            raise ValueError("No verified result for " + stem)
        raw = (lab / (stem + ".self")).read_text(errors="replace")
        if "# Total Lost Samples: 0" not in raw or "cpu-clock:u" not in raw:
            raise ValueError("Expected an intact user CPU profile")
        counts = Counter()
        for size, symbol in re.findall(r"^\s*[\d.]+%\s+(\d+)\s+\[.\]\s+(.+)$", raw, re.M):
            counts[category(symbol.strip())] += int(size)
        if sum(counts.values()) != expected:
            raise ValueError(f"Incomplete sample inventory for {stem}")
        results.append(dict(app=app, operation=op, loops=loops, samples=expected, counts=counts))
    return {"sha256": sha256((lab.parent / f"independentjs{n}").read_bytes()).hexdigest(),
            "driver": sha256((lab / "runner/framework-profile.mjs").read_bytes()).hexdigest(),
            "profiles": results}


def verify(data, trial):
    if data["sha256"] != trial["browsers"]["crowser"]["sha256"]:
        raise ValueError("Executable differs from the timed interactions")
    if data["driver"] != sha256((ROOT / "framework-profile.mjs").read_bytes()).hexdigest():
        raise ValueError("Driver changed")
    if [(p["app"], p["operation"], p["loops"]) for p in data["profiles"]] != WORK:
        raise ValueError("Different work")
    for p in data["profiles"]:
        counts = p["counts"]
        if (set(counts) - set(CATEGORIES) or not all(type(v) is int and v > 0 for v in counts.values())
                or sum(counts.values()) != p["samples"] or p["samples"] <= 0):
            raise ValueError("Bad sample records")


def render(data):
    lines = [
        "# CPU samples during repeated framework operations", "",
        "The [diagnostic driver](../framework-profile.mjs) loads each local application once. "
        "It repeats the indicated operation with changing inputs and checks the final list length and geometry. "
        "The profile includes startup, bundle loading and all iterations. These runs overlap other work. "
        "Use the separate [balanced timings](FRAMEWORKS.md) for latency.", "",
        "| Work | Loops | Samples | " + " | ".join(CATEGORIES) + " |",
        "| --- | ---: | ---: |" + " ---: |" * len(CATEGORIES),
    ]
    for p in data["profiles"]:
        cells = [f"{p['counts'].get(name, 0) / p['samples']:.1%}" for name in CATEGORIES]
        lines.append(f"| {p['app']} {p['operation']} | {p['loops']} | {p['samples']:,} | " + " | ".join(cells) + " |")
    lines += ["", "Each user-mode CPU sample is counted once at its instruction pointer. "
              "Linux perf used a 501 Hz CPU clock and 8 KiB DWARF stacks. Percentages round independently.", "",
              "VM run counts the interpreter loop and inlined work there. Properties covers named property "
              "access and inline cache symbols. Other VM covers the remaining JavaScript engine, parser, AST and strings. "
              "GC counts collector symbols. Web covers bindings, platform APIs and DOM. Rendering includes the style, "
              "layout, text and paint crates. Other includes libraries, allocators and unresolved symbols. "
              "Inlining and symbol names affect attribution. A smaller share does not establish a speedup.", "",
              "[Sample counts](cpu.json) · [Grouping and checks](../cpu_report.py) · [Lab notes](../README.md)", ""]
    return "\n".join(lines)


def main():
    parser = ArgumentParser()
    parser.add_argument("number", type=int)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--lab", type=Path)
    source.add_argument("--check", action="store_true")
    args = parser.parse_args()
    directory = ROOT / f"0.3.1-dev.{args.number}"
    path, report = directory / "cpu.json", directory / "CPU.md"
    data = json.loads(path.read_bytes()) if args.check else extract(args.lab, args.number)
    verify(data, json.loads((directory / "interactions.json").read_bytes()))
    content = render(data)
    if args.check:
        if content != report.read_text(encoding="utf8"):
            raise SystemExit("Profile summary differs")
    else:
        path.write_bytes((json.dumps(data, indent=2) + "\n").encode())
        report.write_bytes(content.encode())
    print(content, end="")


if __name__ == "__main__":
    main()
