"""Replay Blood's checked-in extraction examples against the actual CLI.

The original cases are component tests. These CLI-level results include style,
URL, JS and network policy differences. The --other column measures agreement
with the upstream executable on exactly the same inputs.
"""
import argparse
import collections
import json
import pathlib
import subprocess


def run(binary, case):
    mode = case["mode"]
    command = {"text": "text", "json": "tables", "csv": "tables"}.get(mode, "markdown")
    flags = {"main": ["--main-only"], "csv": ["--format", "csv"],
             "no-links": ["--no-links"], "no-images": ["--no-images"]}.get(mode, [])
    result = subprocess.run([binary, command, "https://example.org/a/", "--html", case["html"],
                             "--no-js", "--timeout", "3000", *flags], capture_output=True, timeout=8)
    if result.returncode:
        return {"error": result.returncode, "stderr": result.stderr.decode(errors="replace")[:200]}
    return result.stdout.decode()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary")
    p.add_argument("cases", type=pathlib.Path)
    p.add_argument("--other")
    p.add_argument("--diff", type=pathlib.Path)
    args = p.parse_args()
    rows = []
    counts = collections.Counter()
    for number,line in enumerate(args.cases.read_text(encoding="utf8").splitlines(),1):
        case = json.loads(line)
        actual = run(args.binary,case)
        other = run(args.other,case) if args.other else case["expected"]
        counts["total"] += 1
        counts["expected"] += int(actual == case["expected"])
        counts["other_expected"] += int(other == case["expected"])
        counts["agreement"] += int(actual == other)
        if actual != other:
            rows.append({"line":number,"mode":case["mode"],"html":case["html"],"expected":other,"actual":actual})
    if args.diff:
        args.diff.write_text("".join(json.dumps(row,ensure_ascii=False)+"\n" for row in rows),encoding="utf8")
    print(json.dumps(dict(counts),indent=2))


if __name__ == "__main__":
    main()
