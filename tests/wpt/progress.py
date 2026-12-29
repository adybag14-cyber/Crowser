"""Compare the independent renderer and its predecessor on the exact same WPT IDs."""
import argparse
from collections import Counter
from compare import LABELS, ROOT, read


def ok(row, program="crowser"):
    return row[program] in ("pass", "pass-blank")


def validate_controls(control, trial):
    data, rows = control
    now, tested = trial
    if rows.keys()!=tested.keys():
        raise ValueError("The inventories differ")
    for field in ("selection_sha256","pin","chromium_sha256","secure_control_repeated"):
        if data[field]!=now[field]:
            raise ValueError("Control mismatch in " + field)
    for key in rows:
        for field in ("chromium","chromium_passed","chromium_total"):
            if rows[key][field]!=tested[key][field]:
                raise ValueError("Different Chromium outcome for " + str(key))


def assess(previous, current, reference):
    before, old=previous
    latest, new=current
    _, blood=reference
    validate_controls(previous,current)
    validate_controls(reference,current)
    result={}
    for kind in LABELS:
        counts=Counter()
        for key,row in new.items():
            if key[0]!=kind:
                continue
            a,b,c,d=ok(old[key]),ok(row),ok(row,"chromium"),ok(blood[key],"blood")
            counts.update(files=1, previous=a,current=b,chrome=c,blood=d,
                          gained=b and not a, lost=a and not b,
                          both=b and c, need=c and not b, extra=b and not c,
                          port_gap=c and d and not b, missed_blood=d and not b,
                          only_rust=b and not d,
                          fixed_port=c and d and b and not a, missed_both=c and not b and not d,
                          shared_subtests=c and b and row["crowser_total"]==row["chromium_total"],
                          blank=row["crowser"]=="pass-blank")
        group=latest["groups"][kind]["all"]
        if (group["files"],group["crowser"],group["chromium"],group["both"])!=(
            counts["files"],counts["current"],counts["chrome"],counts["both"]):
            raise ValueError("Summary count differs from paired results")
        if counts["previous"]+counts["gained"]-counts["lost"]!=counts["current"]:
            raise ValueError("Invalid transition counts")
        result[kind]=counts
    return result


def rate(passed,n):
    return f"{passed:,} ({passed/n:.1%})"


def functional_lead(results):
    row = results["testharness"]
    return row["current"] > row["blood"]


def blood_lead(results):
    return all(results[k]["current"] > results[k]["blood"] for k in ("testharness", "reftest"))


def goal_report(results):
    functional = results["testharness"]
    delta = functional["current"] - functional["blood"]
    if delta > 0:
        status = f"**Crowser leads Blood by {delta:,} functional {'file' if delta == 1 else 'files'}.**"
    elif delta == 0:
        status = "**Functional totals are tied. One more pass would give Crowser the lead.**"
    else:
        status = f"**Blood leads by {-delta:,} functional {'file' if delta == -1 else 'files'}.** Crowser needs {1-delta:,} more passes for a strict lead."
    lines = ["## Blood comparison", "", status, "",
             "Both functional and visual totals lead Blood." if blood_lead(results) else
             "The combined goal requires a strict lead on both functional and visual totals. Crash checks are separate.",
             "", "| Suite | Crowser only | Blood only | Net | More passes to lead |",
             "| --- | ---: | ---: | ---: | ---: |"]
    for kind, label in LABELS.items():
        row = results[kind]
        delta = row["current"] - row["blood"]
        if row["only_rust"] - row["missed_blood"] != delta:
            raise ValueError("Blood comparison disagrees with pass totals")
        need = f"{max(0,1-delta):,}" if kind != "crashtest" else "n/a"
        lines.append(f"| {label} | {row['only_rust']:,} | {row['missed_blood']:,} | {delta:+,} | {need} |")
    return lines


def visual_sensitivity(current, blood):
    """Keep strict totals intact and show the effect of all-white matches."""
    rows = [(row["crowser"], blood[key]["blood"], row["chromium"])
            for key, row in current.items() if key[0] == "reftest"]
    common = [row for row in rows if "pass-blank" not in row]
    nonwhite = [sum(row[i] == "pass" for row in rows) for i in range(3)]
    comparable = [sum(row[i] == "pass" for row in common) for i in range(3)]
    lines = [
        "## Visual sensitivity to all-white matches", "",
        "Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.", "",
        "| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for title, files, scores in [
        ("Count only nonwhite passes for each engine", len(rows), nonwhite),
        ("Remove every ID with an all-white pass in any engine", len(common), comparable),
    ]:
        c, b, chrome = scores
        lines.append(f"| {title} | {files:,} | {c:,} | {b:,} | {chrome:,} | {c-b:+,} |")
    return lines


def main():
    p=argparse.ArgumentParser()
    p.add_argument("--version",default="0.3.0")
    p.add_argument("--previous",default="0.3.0-dev.135")
    p.add_argument("--require-parity",action="store_true",help="Exit unsuccessfully when a Chromium pass is missing")
    p.add_argument("--require-functional-lead", action="store_true",
                   help="Require a strict lead over Blood on all 21,686 functional files")
    p.add_argument("--require-blood-lead",action="store_true",
                   help="Require more functional and visual file passes than Blood on this inventory")
    p.add_argument("--check-only",action="store_true",help="Verify results without rewriting the report")
    args=p.parse_args()
    previous,current,blood=read(args.previous),read(args.version),read("blood-0.1.1")
    results=assess(previous,current,blood)
    before,latest,control=previous[0],current[0],blood[0]
    gaps=any(row["need"] for row in results.values())
    extra=[]
    if args.version=="0.3.1":
        extra.append('- Native bd005ab is the stable release with the follow-up changes to specified URLs, table baselines, slot styles and pending stylesheet imports.')
        extra.append('- See [same-file gaps](COVERAGE.md), [repeated controls](RECHECK.md), [separate repeats](REGRESSIONS.md), [memory](../../js/0.3.1/MEMORY.md), [application checks](../../js/0.3.1/README.md) and [DevTools](../../dev/0.3.1-cdp-latency.md).')
        extra.append('- The [packaged Linux musl run](MUSL.md) uses portable flags and has a separate score.')
    if args.version=="0.3.1-dev.16":
        extra.append('- Native 71e26cd adds literal numeric operations, DOM read reuse, live style and event changes, contextual scripts and complete large JSON results.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.16/README.md) and [DevTools](../../dev/0.3.1-dev.16-cdp-latency.md).')
        extra.append('- The dev.15 portable run exposed truncated CLI responses before its full trial. Dev.14 is the preceding full build. See [portable checks](../../js/0.3.1-dev.16/PORTABLE.md), [direct measurements against 0.3.0](../../js/0.3.1-dev.16/PAIRED-0.3.0.md) and [coverage since 0.3.0](SPRINT.md).')
    if args.version=="0.3.1-dev.14":
        extra.append('- Native cbda005 adds live stylesheet imports, history event ordering, positioned control sizing and typed array writes.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.14/README.md) and [DevTools](../../dev/0.3.1-dev.14-cdp-latency.md).')
        extra.append('- The [additional numeric checks](../../js/0.3.1-dev.14/NUMERIC.md) use a separate set of variants.')
    if args.version=="0.3.1-dev.13":
        extra.append('- Native cbc8121 improves DOM text replacement and event bindings, reuses complete line records, preserves XML namespace declarations and corrects the order of observer callbacks and sibling mutations.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.13/README.md) and [DevTools](../../dev/0.3.1-dev.13-cdp-latency.md).')
        extra.append('- The [round trip diagnostic](../../js/0.3.1-dev.13/ROUND-TRIPS.md) measures the same work in separate requests and one page script.')
    if args.version=="0.3.1-dev.12":
        extra.append('- Native d879a36 improves native collection iteration, direct local writes, weak references to symbols, DOM attribute behavior, detached request state and clipping of adjacent border curves.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.12/README.md) and [DevTools](../../dev/0.3.1-dev.12-cdp-latency.md).')
        extra.append('- The [corner pixel audit](CORNERS.md) and [IndexedDB repeats](indexed-db/REPEAT.md) diagnose specific changes. They do not alter the first-run results.')
    if args.version=="0.3.1-dev.11":
        extra.append('- Native 2136b4e updates direct JavaScript calls, HTML fragment parsing, text layout and stretched absolute sizing. It also implements more DOM geometry operations and corrects microtask error delivery.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.11/README.md) and [DevTools](../../dev/0.3.1-dev.11-cdp-latency.md).')
    if args.version=="0.3.1-dev.10":
        extra.append('- Native 7eb24d7 adds localized text layout, CSS superellipse contours, ordered database scheduling and immutable record snapshots. The callback decoder accepts the two-parameter instruction introduced in dev.9.')
        extra.append('- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md) and [visible corner rendering](CORNERS.md).')
        extra.append('- See [JavaScript results](../../js/0.3.1-dev.10/README.md), [the comparison to dev.8](../../js/0.3.1-dev.10/PAIRED-0.3.1-dev.8.md) and [DevTools measurements](../../dev/0.3.1-dev.10-cdp-latency.md).')
    if args.version=="0.3.1-dev.9":
        extra.append('- Native 41641b3 adds conditional branches, paired argument transfers, direct slot reads, event path reuse and nested text alignment.')
        extra.append('- See [the repeated controls](RECHECK.md), [coverage](COVERAGE.md), [lost-file replays](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript results](../../js/0.3.1-dev.9/README.md) and [DevTools measurements](../../dev/0.3.1-dev.9-cdp-latency.md).')
        extra.append('- The [paired comparison](../../js/0.3.1-dev.9/PAIRED-INTERACTIONS.md) exposed a slower numeric sort. This build retains the measured regression.')
    if args.version=="0.3.1-dev.8":
        extra.append('- All 113 corner-shape pairs were white passes in dev.7. With DOMRectReadOnly available the pages draw. Six pass and 107 fail. A [pixel audit](CORNERS.md) verifies that both sides contain visible content. The full-run outcomes stand.')
        extra.append('- Native eac4a84 adds ephemeral IndexedDB, geometry and file-list cloning, sparse layout indexes and separate URL and POST encodings.')
        extra.append('- The [coverage comparison](COVERAGE.md) tracks passes missed from either control. The [IndexedDB supplement](indexed-db/README.md) uses an additional 829 IDs. These do not contribute to the historical totals.')
        extra.append('- See [the repeated controls](RECHECK.md), [lost-file replays](REGRESSIONS.md), [JavaScript results](../../js/0.3.1-dev.8/README.md) and [DevTools measurements](../../dev/0.3.1-dev.8-cdp-latency.md).')
    if args.version=="0.3.1-dev.7":
        extra.append('- Native 5672dbe includes call dispatch, asynchronous array construction, line box alignment, frame properties and refresh scheduling changes.')
        extra.append('- [Second control runs](RECHECK.md) reuse the same pinned files and deadlines. See [JavaScript and application results](../../js/0.3.1-dev.7/README.md) and [DevTools timing](../../dev/0.3.1-dev.7-cdp-latency.md).')
        extra.append('- [Regression review](REGRESSIONS.md) retains each original result and lists separate retries.')
    if args.version=="0.3.1-dev.6":
        extra.append('- This run tests 5eea85c. Changes include JavaScript comparisons, event handlers, live collections, autofocus, query snapshots, style storage, multipart submission and child document loads. No changes to WPT inputs or budgets.')
        extra.append('- [Second control runs](RECHECK.md) reuse the 0.3.0 Blood and Chrome reruns. [Individual interactions](../../js/0.3.1-dev.6/README.md), [repeated replacement](../../js/0.3.1-dev.6/REPLACEMENT.md) and [live DevTools](../../dev/0.3.1-dev.6-cdp-latency.md) use separate measurements.')
        extra.append('- [Repeat outcomes](REGRESSIONS.md) include every file lost since the full dev.5 run. Retry passes leave the original results unchanged.')
    if args.version=="0.3.1-dev.5":
        extra.append('- Native source 5620e95 adds line and position reuse, frame and timer changes, a bounded HTML encoding scan, joint iterators and transfers of JavaScript temporaries. WPT selection, timeouts and reference checks are unchanged.')
        extra.append('- [Second control runs](RECHECK.md) use the 0.3.0 reruns for both reference engines. [JavaScript timings](../../js/0.3.1-dev.5/README.md) and [DevTools latency](../../dev/0.3.1-dev.5-cdp-latency.md) use independent timing rounds.')
        extra.append('- [Lost passes and repeats](REGRESSIONS.md) show every file that passed on dev.4 and failed in this full run.')
    if args.version=="0.3.1-dev.4":
        extra.append('- The native build at 7b3512d includes per-realm helper compilation, array writes, generated text and root background changes. It uses the same 50,743 test IDs and per-file budgets as dev.3.')
        extra.append('- [Second control runs](RECHECK.md) reuse the two 0.3.0 reference reruns. [Heavy JavaScript](../../js/0.3.1-dev.4/README.md) and [live DevTools](../../dev/0.3.1-dev.4-cdp-latency.md) use separate timing trials.')
        extra.append('- [All passes lost since dev.3](REGRESSIONS.md) have their original full-run outcomes and separate repeats.')
    if args.version=="0.3.1-dev.3":
        extra.append('- The native f6e25d5 build covers frame scheduling, script adoption, live viewport capture, CSS changes, line reuse, numeric comparisons and wrapper identity. Later array, bootstrap and generated-content work is outside this snapshot.')
        extra.append('- The [second reference measurements](RECHECK.md) use the controls from the 0.3.0 rerun. See [interaction timings](../../js/0.3.1-dev.3/README.md), [framework timings](../../js/0.3.1-dev.3/FRAMEWORKS.md), the [paired diagnostic](../../js/0.3.1-dev.3/PAIRED.md) and [live DevTools measurements](../../dev/0.3.1-dev.3-cdp-latency.md).')
        extra.append('- The [repeat of lost passes](REGRESSIONS.md) keeps every original result. Concurrent development can affect deadlines.')
    if args.version=="0.3.1-dev.2":
        extra.append('- The native 8808895 checkpoint includes VM callbacks, object creation, DOM collections, shadow event paths, text reuse and loading-document navigation. Parser scheduling work began after this snapshot.')
        extra.append('- The [second reference runs](RECHECK.md) use the same Blood and Chrome measurements as the release recheck. See the [JavaScript measurements](../../js/0.3.1-dev.2/README.md), [frameworks](../../js/0.3.1-dev.2/FRAMEWORKS.md) and [persistent controller](../../dev/0.3.1-dev.2-cdp-latency.md).')
        extra.append('- The [lost-file repeat](REGRESSIONS.md) leaves every initial result intact. Concurrent development may affect deadlines.')
        extra.append("- Against 0.3.0 the only lost pass was the XHR byte-order-mark file. The [four isolated repeats](xhr-repeats.csv) ran that file and its worker variant on 8808895 with one worker. Against dev.1, the only lost pass was the corresponding Fetch test. Both full-run failures remain in the totals.")
    if args.version=="0.3.1-dev.1":
        extra.append('The native 9e185b9 checkpoint introduces changes to JavaScript class initialization, property reads, array iteration, sorting, JSON and layout. Work on for-in loops came later.')
        extra.append('See the [fresh control check](RECHECK.md) and [independent script measurements](../../js/0.3.1-dev.1/README.md). Concurrent development can affect file deadlines.')
        extra.append("The [six-file repeat](REGRESSIONS.md) passed all six original misses without modifying this score. The [DevTools timings](../../dev/0.3.1-dev.1-cdp-latency.md) use the same executable. The reference measurements in RECHECK.md are from the 0.3.0 control rerun.")
    if args.version=="0.3.0":
        extra.append("- The 0.3.0 release uses the independent Rust engine. This full run uses the same source as the portable packages, built separately for the local CPU.")
        extra.append("- [Fresh Blood and Chrome comparisons](RECHECK.md) keep every outcome of the new control runs. The tables here retain the archived controls to support comparisons with dev.135.")
        extra.append("- Download the [offline file explorer](explore.html) to search all 50,743 IDs. The [separate repeat of lost passes](REGRESSIONS.md) leaves this comparison unchanged.")
        extra.append("- The [earlier full preflight](../preflight-fb2153d/README.md) records the preceding binary, before fixes to MCP, iframe text, popovers and stylesheet redirects. Every file here ran again on the final release binary.")
        extra.append("- This build adds changes to form controls, observers, cross-document transitions, canvas, line breaking, rendered text, frame documents, workers, modules and browser control since [rc.7](../0.3.0-rc.7/README.md).")
    if args.version=="0.3.0-rc.7":
        extra.append("- The optimized build at 499fef5 includes SVG and CSS effects, anchor positioning, highlight painting, progressive responses and worker imports. Concurrent development can affect deadlines.")
        extra.append("- This [comparison with fresh controls](RECHECK.md) predates the latest input, select, observer, event dispatch and module changes.")
    if args.version=="0.3.0-rc.6":
        extra.append("- This checkpoint uses the optimized 314ab48 binary, the same manifest and the archived controls. Concurrent development can affect timeouts.")
        extra.append("- Changes since rc.3 include content visibility, target isolation, WebVTT, stylesheets and the blank navigation fix. It predates the backdrop, clipping, text and anchor work.")
        extra.append("- The [new comparison](RECHECK.md) uses the two fresh control runs on the same IDs.")
    if args.version=="0.3.0-rc.3":
        extra.append("- This is an intermediate native checkpoint at 1b2e9c7, using the same ID list, deadlines and controls as dev.135. Concurrent development activity can affect timeouts.")
        extra.append("- The run includes form data, frame, XHR, flex fragmentation, baseline, paint order and gap improvements. Later policy, controller and layout work is outside this snapshot.")
        extra.append("- See [fresh controls](RECHECK.md) for the complete Blood and Chrome reruns. The result above retains the archived controls.")
    if args.version=="0.3.0-dev.135":
        extra.append("- The 6942aa0 run used the same pinned files, controls, deadlines and worker counts as dev.133. Concurrent activity can affect timing.")
        extra.append("- The browser limits nesting in dynamic scripts, regular expressions and recursive data traversal, distinguishes computed pseudo-elements from selector patterns and checks link ownership before navigation.")
    if args.version=="0.3.0-dev.133":
        extra.append("- The 6a9031c run used the same pinned files, controls, deadlines and worker counts as dev.116. Concurrent activity can affect timing.")
        extra.append("- The build adds named view transitions, transferred canvases, modern canvas colors, grid sizing, tree-dependent keyframes, module loading, controller support and parser improvements.")
    if args.version=="0.3.0-dev.116":
        extra.append("- The a4e483a run used the same pinned files, controls, deadlines and worker counts as dev.112. Concurrent activity can affect timing.")
        extra.append("- This build adds orthogonal sizing and bidi fixes, streaming Fetch text, ruby annotations, CSS text decoration and clipped hit testing in HTML and SVG.")
    if args.version=="0.3.0-dev.112":
        extra.append("- The 466a5c8 run used the same pinned files, controls, deadlines and worker counts as dev.106. Concurrent activity can affect timing.")
        extra.append("- This run adds DOM root tracking and cloning, keyboard and pointer state, selection and caret APIs, hit testing and SVG geometry.")
    if args.version=="0.3.0-dev.106":
        extra.append("- The 2020986 run used the same pinned files, controls, deadlines and worker counts as dev.98. Concurrent activity can affect timing.")
        extra.append("- Changes include transform-aware scrolling, smooth scroll completion, iframe layout, resolved CSS offsets, named anchor fallbacks, conditional visibility and shared control rendering.")
    if args.version=="0.3.0-dev.98":
        extra.append("- The 271616b run used the same pinned files, controls, deadlines and worker counts as dev.90. Concurrent activity can affect timing.")
        extra.append("- Changes include wrapped columns and fragmentation, text breaks and tabs, SVG transforms, grid and flex positioning, image sets, gradient paint, text ranges, selection and CSS highlights.")
    if args.version=="0.3.0-dev.90":
        extra.append("- The bf03ed4 run used the same pinned files, controls, deadlines and worker counts as dev.85. Concurrent activity can affect timing.")
        extra.append("- Changes include anonymous blocks, bidi ordering, principal writing modes, replaced element sizing, embedded surfaces and motion paths.")
    if args.version=="0.3.0-dev.85":
        extra.append("- The 1454fd5 run used the same pinned files, controls, deadlines and worker counts as dev.79. Concurrent activity can affect timing.")
        extra.append("- This build adds visibility and delay for observers, live storage estimates, baseline alignment, document URL and CSS fixes, and frame parser and referrer handling.")
    if args.version=="0.3.0-dev.79":
        extra.append("- The 99d1992 run used the same pinned files, controls, deadlines and worker counts as dev.72. Concurrent activity can affect timing.")
        extra.append("- This run includes scroll-state queries, animation events, refresh and opener navigation, system colors, typed CSS and HTML template updates.")
    if args.version=="0.3.0-dev.72":
        extra.append("- The b016285 run used the same inventory, deadlines, controls and worker counts as dev.65. Concurrent development activity may affect timing.")
        extra.append("- Changes include worker and broadcast messaging, same-origin callbacks, UTF-16 JSON, stylesheets, keyframe editing, registered custom properties, additive animation and lazy media.")
    if args.version=="0.3.0-dev.65":
        extra.append("- The ac3fca4 run used 12 functional, eight visual and three crash workers on the same selection and deadlines as dev.60. Other activity can affect timings.")
        extra.append("- This build includes parser scheduling, image and canvas changes, media decoding, module loading, sandboxed history checks and document input streams.")
    if args.version=="0.3.0-dev.60":
        extra.append("- The 48c6d55 run used 12 functional, eight visual and three crash workers, with the same inventory, controls and deadlines as dev.56. Other builds and tests can affect timing.")
        extra.append("- This checkpoint includes joint session history, XHR, byte ranges, scoped view transitions and allocation and sandbox changes. Later parser and canvas changes are outside this comparison.")
    if args.version=="0.3.0-dev.56":
        extra.append("- The b2757cf run used 12 functional, eight visual and three crash workers on the same inventory and deadlines as dev.49. Scheduling and other builds can affect timeouts.")
        extra.append("- This checkpoint includes frame targeting, locations, agent cluster decisions, WebAssembly, CSS scoping, frame sandbox and lazy loading, custom element recursion limits and canvas stroke fixes.")
    if args.version=="0.3.0-dev.49":
        extra.append("- The b965581 run used 12 functional, eight visual and three crash workers. Dev.40 used two crash workers. Deadlines and the complete selection were unchanged. Other development work ran concurrently and may affect timing.")
        extra.append("- Dev.49 includes HTTP/2 WebSockets, CSS projection, top layer elements, custom element internals, HTML tokenization, File API and canvas changes. Later navigation and cascade work is outside this comparison.")
    if args.version=="0.3.0-dev.40":
        extra.append("- The 384899b comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.")
        extra.append("- This run adds DOM traversal and append changes, CSS gap decorations, scoped registries, shadow parsing and slot assignment, aspect ratios and lazy document editing. Native and portable executables have different CPU flags.")
    if args.version=="0.3.0-dev.33":
        extra.append("- The cb76b14 comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.")
        extra.append("- The changes since dev.26 cover typed CSS, nested observer geometry, scroll snapping and anchoring, grid track queries, positioning and network iframe embedding policies. Controller, portable CPU and native benchmark checks remain separate.")
    if args.version=="0.3.0-dev.26":
        extra.append("- The b4357e7 comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.")
        extra.append("- This run includes multicolumn layout, repeated JS string additions, WebVTT text tracks, and an intermediate redirect permission check. The portable preview binaries have separate CPU flags and validation.")
    if args.version=="0.3.0-dev.23":
        extra.append("- The 1a75c61 comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.")
        extra.append("- This run includes transferable ports and streams, same-origin window assignments, collapsed table borders, counter styles, CSS alignment and logical inline positioning. The published dev.17 binaries predate these changes.")
    if args.version=="0.3.0-dev.17":
        extra.append("- The 00ca656 comparison uses 12 functional, eight visual and two crash workers. The file inventory and deadlines match 249d7d1. Background activity can affect timeouts.")
        extra.append("- This combines dev.14 through dev.17, including XML, Shadow DOM parts, text metrics, form lists, storage, CSS rule editing, vector fitting, scripts and messaging. Portable builds override the CPU flags and are outside this measurement.")
    if args.version=="0.3.0-dev.13":
        extra.append("- The 249d7d1 run uses 12 functional, eight visual and two crash workers under the same limits as 2b105b1. Concurrent builds and scheduling can affect timeouts.")
        extra.append("- This checkpoint covers float wrapping, scrollports, sticky positioning, compositing, responsive images, Origins and canvas dimensions. Subsequent XML changes are outside this comparison.")
    if args.version=="0.3.0-dev.12":
        extra.append("- The 2b105b1 run uses 12 functional, eight visual and two crash workers under the same limits as 79dc205. Concurrent builds and scheduling can affect timeouts.")
        extra.append("- This build includes live table collections, direction and language inheritance, stylesheet decoding, relative selector invalidation and SVG background sizing. The subsequent float, scroll and canvas changes are outside this comparison.")
    if args.version=="0.3.0-dev.11":
        extra.append("- The 79dc205 run uses 12 functional, eight visual and two crash workers. It has the same per-file deadlines as 88013a9. Scheduling and concurrent builds may affect timeouts.")
        extra.append("- This checkpoint combines private HTTP caching, masks, clipping, tile spacing, CSS transitions, animations and scripted keyframes. It predates the direction and stylesheet encoding work.")
    if args.version=="0.3.0-dev.9":
        extra.append("- The 88013a9 run uses 12 functional, eight visual and two crash workers. The same control IDs and deadlines apply. Scheduling can affect timeouts.")
        extra.append("- This checkpoint includes containment, visibility, typed module imports, form ranges, navigation between cells, frame lookups and SVG pattern rendering. The subsequent cache and masking work is outside this comparison.")
    if args.version=="0.3.0-dev.8":
        extra.append("- The 2b394c1 run uses 12 functional, eight visual and two crash workers. Both complete comparisons use the same per-file deadlines. Background work and differences in scheduling can affect timeouts.")
        extra.append("- This version includes canvas groups, WebSocket byte accounting, XML namespace serialization, editing, script scheduling, inline spacing and orthogonal layout. Further changes on main are outside the measurement.")
    if args.version=="0.3.0-dev.7":
        extra.append("- The 96ee925 run and ef8747c used 12 functional, eight visual and two crash workers. Timing-sensitive results may vary. The recording includes all errors and timeouts.")
        extra.append("- This build includes the history and dialog work, Streams and Fetch integration, XMLHttpRequest documents, anonymous tables, writing modes and positioned layout. Later changes are outside this comparison.")
    if args.version=="0.3.0-dev.5":
        extra.append("- This later run used 12 functional workers, eight visual workers and two crash workers. The three earlier development runs used eight, five and two. The per-file deadlines stayed fixed. Higher concurrency can change scheduling and timeouts.")
        extra.append("- The primary change since aa66453 is live event streaming plus controller work. A further same-address history and modal dialog change on main was tested separately. All 144 selected history files retained their pass/fail status in that focused check.")
    lines=[
        "# Independent engine WPT results","",
        f"Tested [Crowser {args.version}](https://github.com/adybag14-cyber/Crowser/commit/{latest['revision']}) on Linux x64 against Crowser {args.previous}, Blood Browser 0.1.1 and Chrome for Testing headless shell {latest['chromium']}. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.","",
        "**Chromium parity remains open.**" if gaps else "Every Chromium file pass is present in this run.",
        "",
        f"| Suite | Files | {args.previous} | {args.version} | Blood | Chromium |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind,label in LABELS.items():
        r=results[kind]
        rates=" | ".join(rate(r[name],r["files"]) for name in ("previous","current","blood","chrome"))
        lines.append(f"| {label} | {r['files']:,} | {rates} |")
    lines.extend(["", *goal_report(results)])
    lines.extend(["","## File-by-file comparison","",
        "A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.","",
        "| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for kind,label in LABELS.items():
        r=results[kind]
        lines.append(f"| {label} | {r['gained']:,} | {r['lost']:,} | {r['current']-r['previous']:+,} | {r['both']:,} | {r['need']:,} | {r['port_gap']:,} | {r['extra']:,} |")
    lines.extend(["", *visual_sensitivity(current[1],blood[1])])
    f=results["testharness"]
    v=results["reftest"]
    fg=latest["groups"]["testharness"]["all"]
    lines.extend(["","## Scope and limitations","",
        f"- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, {f['shared_subtests']:,} also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported {fg['crowser_passing_subtests']:,} passing subtests of {fg['crowser_subtests']:,} reported. Chromium reported {fg['chromium_passing_subtests']:,} of {fg['chromium_subtests']:,}.",
        f"- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes {v['blank']:,} entirely white passes. Removing those leaves {v['current']-v['blank']:,} other passes. Some references are intentionally empty.",
        "- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.",
        *extra,
        "- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.","",
        "## Feature groups","",
        "The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.",""])
    for kind in ("testharness","reftest"):
        earlier=before["groups"][kind]
        this=latest["groups"][kind]
        reference=control["groups"][kind]
        rows=[k for k in this if k!="all"]
        rows.sort(key=lambda x:this[x]["files"]-this[x]["crowser"], reverse=True)
        areas=[k for k in ["encoding","workers","streams","fetch","xhr","websockets","selection","eventsource","dom","html/canvas","html/semantics","html/syntax","css/css-conditional","css/selectors","css/css-grid","css/css-contain","css/css-typed-om","css/css-sizing","css/CSS2","css/css-text","css/filter-effects","css/css-writing-modes","css/css-backgrounds","css/css-transforms","css/css-fonts"] if k in this]
        if args.version in ("0.3.0-dev.23", "0.3.0-dev.26", "0.3.0-dev.33", "0.3.0-dev.40"):
            areas += [k for k in ["webmessaging","css/css-tables","css/css-counter-styles","css/css-align"] if k in this]
        if args.version == "0.3.0-dev.40":
            areas += [k for k in ["css/css-gaps","custom-elements","shadow-dom","dom/ranges","html/editing"] if k in this]
        if args.version in ("0.3.0-dev.33", "0.3.0-dev.40"):
            areas += [k for k in ["intersection-observer", "css/css-scroll-snap", "css/css-scroll-anchoring", "css/css-anchor-position", "css/cssom-view", "content-security-policy"] if k in this]
        if args.version in ("0.3.0-dev.26", "0.3.0-dev.33", "0.3.0-dev.40"):
            areas += [k for k in ["css/css-multicol", "css/css-break"] if k in this]
        if args.version in ("0.3.0-dev.98", "0.3.0-dev.106", "0.3.0-dev.112", "0.3.0-dev.116", "0.3.0-dev.133", "0.3.0-dev.135"):
            areas += [k for k in ("css/css-images", "css/css-multicol", "css/css-break",
                                   "css/css-highlight-api", "css/css-pseudo", "css/css-position",
                                   "css/cssom-view", "css/cssom", "css/css-ui", "css/css-overflow",
                                   "css/css-anchor-position", "css/css-scroll-snap", "css/css-values",
                                   "dom/nodes", "dom/ranges", "css/motion") if k in this]
        if args.version in ("0.3.0-dev.116", "0.3.0-dev.133", "0.3.0-dev.135"):
            areas += [k for k in ("css/css-text-decor", "css/css-ruby", "css/css-writing-modes", "css/css-text/white-space",
                                   "css/css-masking", "fetch/api/body", "fetch/api/headers", "fetch/api/request", "fetch/api/response") if k in this]
        if args.version in ("0.3.0-dev.112", "0.3.0-dev.116", "0.3.0-dev.133", "0.3.0-dev.135"):
            areas += [k for k in ("shadow-dom", "selection", "html/editing") if k in this]
        if args.version in ("0.3.0-dev.133","0.3.0-dev.135"):
            areas += [k for k in ("css/css-view-transitions", "css/css-values", "css/css-animations",
                                   "css/css-transitions", "css/css-grid", "html/canvas", "html/canvas/element",
                                   "html/canvas/offscreen", "html/semantics", "html/syntax", "fetch/metadata") if k in this]
        areas+=sorted(rows,key=lambda k:this[k]["chromium"]-this[k]["both"],reverse=True)[:8]
        lines.extend(["### "+LABELS[kind],"",f"| Directory | Files | {args.previous} | {args.version} | Net | Blood | Chromium | Missing Chromium passes |",
                      "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"])
        for key in dict.fromkeys(areas):
            x,y=earlier[key],this[key]
            lines.append(f"| {key} | {y['files']:,} | {x['crowser']:,} | {y['crowser']:,} | {y['crowser']-x['crowser']:+,} | {reference[key]['blood']:,} | {y['chromium']:,} | {y['chromium']-y['both']:,} |")
        lines.append("")
    lines.extend(["## Data","",
        f"SHA-256 of the native Rust executable is `{latest['crowser_sha256']}`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.",
        "",
        f"[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../{args.previous}/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)",""])
    if not args.check_only:
        (ROOT/args.version/"README.md").write_text("\n".join(lines),encoding="utf8")
    print("\n".join(lines[:lines.index("## File-by-file comparison")]))
    if ((args.require_parity and gaps)
            or (args.require_blood_lead and not blood_lead(results))
            or (args.require_functional_lead and not functional_lead(results))):
        raise SystemExit(1)


if __name__=="__main__":
    main()
