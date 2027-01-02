"""Verify all framework and process-memory goals against the same two local controls."""
from argparse import ArgumentParser
from pathlib import Path
from statistics import median

from current_controls import control_version
from framework_report import FRAMEWORKS, OPERATIONS, load
from memory_report import LISTS, APPS
from report import BASE, ROOT, ENGINES, app_check, interval, read, result_check
from tree_memory import validate_tree, values


def verified(folder):
    timings = result_check(folder / "interactions.json")
    frameworks = load(folder)
    identities = timings["browsers"]
    if timings["runs"] != 48 or frameworks["runs"] != 12:
        raise ValueError("Expected complete current-control trials")
    control_version(identities)
    if (identities["chrome"] != read(ROOT / BASE / "interactions.json")["browsers"]["chrome"]
            or frameworks["manifest"] != read(ROOT / BASE / "frameworks.json")["manifest"]):
        raise ValueError("Unexpected Chrome build or framework bundle")
    reference = read(ROOT / BASE / "crowser-apps.json")
    scores = {key: app_check(folder / (key+"-apps.json"), key, reference,
                            identities[key]["sha256"])[0] for key in ENGINES}
    if any(case["errors"] for case in frameworks["scenarios"]):
        raise ValueError("Incomplete or invalid framework output")
    trees = {key: validate_tree(folder, key, timings, frameworks) for key in ENGINES}
    return timings, frameworks, scores, trees


def elapsed_verdict(samples):
    medians = {key: median(sample[key] for sample in samples) / 1e6 for key in ENGINES}
    comparisons = {key: interval([(r["crowser"], r[key]) for r in samples])[0] for key in ENGINES[1:]}
    return medians, comparisons


def rows(data):
    timings, apps, _, _ = data
    for case in apps["scenarios"]:
        for op in OPERATIONS:
            samples = [{key: r["ns"][key][op] for key in ENGINES} for r in case["samples"]]
            yield case["id"], op, *elapsed_verdict(samples)
    for job in timings["jobs"]:
        yield "interaction", job["title"], *elapsed_verdict([r["ns"] for r in job["samples"]])


def render(root, baseline, candidate):
    paths = [root / ("interactions-"+ver) for ver in (baseline, candidate)]
    older, current = [verified(folder.resolve()) for folder in paths]
    for data, version in zip((older, current), (baseline, candidate)):
        if data[0]["browsers"]["crowser"]["product"] != "Crowser/" + version:
            raise ValueError("Different Crowser version")
    for control in ENGINES[1:]:
        if older[0]["browsers"][control] != current[0]["browsers"][control]:
            raise ValueError("Different controls")
    if (any(older[0][k] != current[0][k] for k in ("cpu", "platform", "arch", "node", "sources", "png"))
            or older[1]["manifest"] != current[1]["manifest"]):
        raise ValueError("Different machine, driver or applications")

    wins = {"framework": 0, "interaction": 0, "memory": 0, "improved": 0}
    goals = {"framework": len(FRAMEWORKS)*len(OPERATIONS), "interaction": 9,
             "memory": len(LISTS+APPS), "improved": len(LISTS+APPS)}
    lines = [f"# Local performance goals for {candidate}", "",
             "All browsers ran the same verified production applications. Each operation used 12 rounds for the "
             "frameworks and 48 rounds for the interaction group. A win requires the full paired 95% bootstrap "
             "interval to favor Crowser against each reference. The intervals are per operation. "
             "Times include the DevTools round trip. All times are medians in milliseconds.", ""]
    outcomes = list(rows(current))
    for group, title in (("framework", "Framework rendering"), ("interaction", "Other browser operations")):
        lines.extend(["## "+title, "",
                      "| Task | Crowser | Blood | Chrome | vs Blood | vs Chrome |",
                      "| --- | ---: | ---: | ---: | --- | --- |"])
        for framework, op, ms, verdicts in outcomes:
            if (framework == "interaction") != (group == "interaction"):
                continue
            task = op if group == "interaction" else framework.title()+" "+op
            wins[group] += int(all(result == "faster" for result in verdicts.values()))
            lines.append("| "+task+" | "+" | ".join(f"{ms[k]:.2f}" for k in ENGINES)
                         +" | "+" | ".join(verdicts[k] for k in ENGINES[1:])+" |")
        lines.extend(["", f"Crowser beat both references on {wins[group]} of {goals[group]} operations.", ""])

    lines.extend(["## Process memory", "",
                  "The table compares median proportional set size across three fresh browser process trees per task. "
                  "The last sample follows 96 list replacements or eight cycles of four framework operations. "
                  "The closed sample follows navigation to an idle page and disposal. Values are MiB. "
                  "The change from the earlier Crowser run is descriptive because the runs were separate. "
                  "A negative change indicates less memory in the later build.", "",
                  f"| Task | {baseline} | {candidate} | Change | Blood | Chrome | Crowser after close |",
                  "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for task in LISTS + APPS:
        first = values(older[3]["crowser"], task)[2]
        last = {key: values(current[3][key], task) for key in ENGINES}
        active = last["crowser"][2]
        wins["memory"] += int(all(active < last[k][2] for k in ENGINES[1:]))
        wins["improved"] += int(active < first)
        lines.append(f"| {task} | {first:.2f} | {active:.2f} | {active-first:+.2f} | "
                     f"{last['blood'][2]:.2f} | {last['chrome'][2]:.2f} | {last['crowser'][4]:.2f} |")
    lines.extend(["", f"Crowser used less memory than both controls in {wins['memory']} of {goals['memory']} tasks "
                  f"and improved on {baseline} in {wins['improved']} of {goals['improved']}.", "",
                  "## Application results and evidence", ""])
    for product in ENGINES:
        browser = current[0]["browsers"][product]
        label = "Blood " + control_version(current[0]["browsers"]) if product == "blood" else browser["product"]
        lines.append(f"- {label} passed {current[2][product]}/92. SHA-256 `{browser['sha256']}`")
    lines += ["", "The Blood executable advertises a Chrome-compatible product string over DevTools. "
              "The report identifies it by its pinned executable digest."]
    lines.extend(["", "[Timings and intervals](README.md) · [Process samples](PROCESS-MEMORY.md) · "
                  f"[Earlier measurements](../interactions-{baseline}/README.md)", ""])
    return "\n".join(lines), wins, goals


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--require", nargs="+", choices=("framework", "interaction", "memory", "improved"))
    args = parser.parse_args()
    if any(Path(v).name != v or not v.startswith("0.") for v in (args.baseline,args.candidate)):
        parser.error("Expected version labels")
    text, wins, goals = render(args.folder, args.baseline, args.candidate)
    path = args.folder / ("interactions-"+args.candidate) / "GOALS.md"
    if args.check:
        if path.read_text(encoding="utf-8") != text:
            raise ValueError("Different local performance report")
    else:
        path.write_bytes(text.encode())
    for key, total in goals.items():
        print(key, wins[key], "/", total)
    if args.require and any(wins[k] < goals[k] for k in args.require):
        raise SystemExit("One or more requested performance goals remain open")
