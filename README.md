# Crowser

Crowser is an independent Rust port of [Blood Browser](https://github.com/context-dot-dev/blood-browser) for extracting, automating and capturing web pages. The CLI, HTTP service and automation endpoints run in one native program. Chromium and Blood are separate test controls. Neither is required at runtime.

[Download 0.3.3](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.3) · [Full WPT comparison](#full-wpt-comparison) · [Build](#build) · [Read a page](#read-a-page) · [Capture](#capture) · [Automate](#automate)

## Crowser 0.3.3

### Downloads

Choose the [0.3.3 archive](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.3) for your operating system and processor.

| Platform | x64 | ARM64 |
| --- | --- | --- |
| Windows | [x64 zip](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-windows-x64.zip) | [arm64 zip](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-windows-arm64.zip) |
| macOS | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-macos-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-macos-arm64.tar.gz) |
| Linux glibc | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-linux-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-linux-arm64.tar.gz) |
| Linux musl | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-linux-musl-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-linux-musl-arm64.tar.gz) |
| Android CLI | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-android-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/crowser-0.3.3-android-arm64.tar.gz) |

Verify the archive against [SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/SHA256SUMS). Extract it and run `./crowser version` or `.\crowser.exe version`. The [packaging guide](packaging/README.md) covers system requirements and verification. Android builds are command-line programs for API 26 and later. Use trusted inputs in isolation and read the [boundaries](#boundaries) before enabling remote control.

The [release checks](packaging/README.md#033-release-evidence) use `packaging/verify.py` and `packaging/check_upload.py` to verify all ten platform archives. They include native Mac and Android Bionic runtime checks.

### What changed

- The **JavaScript engine and JIT** now support direct JS-to-JS calls and deferred frame materialization. The Linux x86-64 baseline JIT enforces W^X and uses inline caches for object shapes and dense arrays. The engine pools inline object storage, and `boa_gc` uses generational nursery collection. All 20 operations in the [paired 1,000-row framework tests](#javascript-rendering-and-memory) improved over 0.3.2, with Svelte move up to 3.76× faster.
- **Layout, DOM and styling** improvements include shared styles between siblings, layout reuse for uniform text blocks, static tables for reflected accessors, incremental DOM moves and O(1) node-table lookups.
- **Web platform coverage (+94,569 named WPT checks)** includes 4,202 more passes for WebDriver Classic and BiDi. Crowser also improves editing and input events, Shadow DOM `referenceTarget`, WebGL IDL, the Sanitizer API and `URLPattern`.
  - WebCrypto expands support for P-521, ChaCha20-Poly1305, AES-OCB, SHA-3, cSHAKE, TurboSHAKE, KMAC, ML-DSA, ML-KEM, Argon2 and KangarooTwelve.
  - Rendering changes cover HTML, SVG, MathML, the CSS cascade, selectors, transitions, scroll-driven animations, view transitions and anchor positioning.
  - WebAssembly expands multi-memory, GC and JSAPI support. Other changes cover Web Audio, WebCodecs, WebRTC, Cache Storage, Service Workers, Trusted Types, Server Timing, Resource Timing and Encoding.

[Engine guide](ENGINE.md) · [Capabilities and limits](COVERAGE.md) · [Testing](TESTING.md) · [Plan](PLAN.md) · [Work log](WORKLOG.md)

## Full WPT comparison

This comparison covers all **130,328 URLs** and **2,286,038 named subtests** across the seven groups in [Chrome stable run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) at [WPT revision 9aa0ce3053](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b).

### Named subtests passed

| Group | Checks | Crowser 0.3.3 | Blood 0.1.12 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| Browser functionality | 2,220,602 | 2,095,114 | 1,956,023 | 2,157,780 |
| JavaScript (Test262) | 54,173 | 53,475 | 53,257 | 52,698 |
| WebDriver | 10,878 | 10,169 | 10,105 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| **Total** | 2,286,038 | 2,159,143 | 2,019,385 | 2,221,027 |
| Pass rate | | 94.45% | 88.34% | 97.16% |

Crowser 0.3.3 passed **139,758 more named checks than Blood 0.1.12** (re-run locally on the same machine), **94,569 more than Crowser 0.3.2** (2,064,574 / 90.31%) and **61,884 fewer than Chrome 159**.

Checks match by URL, exact name and occurrence. Missing results receive zero credit. A passing subtest counts even if another subtest on the page failed. Screen references, print references and crash checks record results at the URL level.

| Browser | Matching names | Missing names | Extra local names | Passed among shared checks |
| --- | ---: | ---: | ---: | ---: |
| Crowser 0.3.3 | 2,271,226 | 14,812 | 3,996 | 2,135,914 |
| Blood 0.1.12 | 2,230,278 | 55,760 | 3,201 | 2,017,188 |
| Chrome 159 | 2,286,038 | 0 | 0 | 2,169,425 |

All three browsers reported 2,226,789 identical checks. The headline pass rates use the full Chrome list.

[Named results and search instructions](bench/wpt/0.3.3/SUBTESTS.md) · [All individual outcomes, compressed JSON Lines](bench/wpt/0.3.3/subtests.jsonl.gz)

### Complete URLs passed

| Group | URLs | Crowser 0.3.3 | Blood 0.1.12 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| Browser functionality | 41,914 | 23,897 | 21,527 | 34,931 |
| JavaScript (Test262) | 54,174 | 53,476 | 53,258 | 52,698 |
| Screen references | 30,460 | 20,514 | 19,391 | 26,060 |
| Crash checks | 2,285 | 2,281 | 2,283 | 2,241 |
| Print references | 467 | 265 | 226 | 419 |
| WebDriver | 727 | 489 | 522 | 548 |
| Accessibility | 301 | 299 | 0 | 251 |
| **Total** | 130,328 | 101,221 | 97,207 | 117,148 |
| Pass rate | | 77.67% | 74.59% | 89.89% |

Crowser passed 4,014 more URLs than Blood (+1,519 over Crowser 0.3.2's 99,702) and 15,927 fewer than Chrome. It missed 6,250 URLs that Blood passed and 19,551 that Chrome passed.

A testharness, Test262, WebDriver or accessibility page needs an OK harness result and at least one named check, all passing. The remaining groups use their page verdict. Errors, skipped pages and timeouts stay in the denominator.

<details>
<summary>How the results were measured</summary>

Crowser ran on Linux x64 using the [0.3.3 runtime source](https://github.com/adybag14-cyber/Crowser/commit/d931ad29afec8442a8c2da56e30213e4cd049e2d) and native CPU settings. We re-ran Blood 0.1.12 locally on the same host and inventory. Chrome 159.0.8154.112 supplied the published Ubuntu 22.04 reference. The local results have not been submitted to wpt.fyi.

- Both local browsers used 10 workers for testharness, Test262, screen references and crash checks in isolated batches of up to 10,000 URLs. Print used 4 workers.
- Crowser used 3 WebDriver workers and 1 accessibility worker. Blood used 5 and 4 respectively. Blood's accessibility checks ended in setup errors before they could measure individual role or property mappings.
- The direct runner lacks a testdriver action bridge and HTTP/3 support. Those URLs remain in the totals. The [inventory guide](bench/wpt/dashboard/README.md) explains the nonempty result rule. The [limitations](bench/wpt/0.3.3/README.md#limitations) include blank reference passes.
- The [0.3.2 report](bench/wpt/0.3.2/README.md) retains the earlier results for both local browsers.

</details>

[Full report and limitations](bench/wpt/0.3.3/README.md) · [Per-URL CSV](bench/wpt/0.3.3/urls.csv.gz) · [Run metadata](bench/wpt/0.3.3/comparison.json) · [Previous 0.3.2 snapshot](bench/wpt/0.3.2/README.md)

[Download the HTML viewer](https://github.com/adybag14-cyber/Crowser/raw/refs/tags/v0.3.3/bench/wpt/0.3.3/explorer.html) and [the matching gzip archive](https://github.com/adybag14-cyber/Crowser/raw/refs/tags/v0.3.3/bench/wpt/0.3.3/subtests.jsonl.gz). Open the HTML file locally, select **Load subtest names** and choose the matching archive. You can then expand a URL to compare individual checks across browsers.

## JavaScript rendering and memory

### Crowser 0.3.3 vs 0.3.2

Crowser 0.3.3 was faster on **all 20 framework operations** in 12 balanced rounds on Linux x64. The tests paired the 0.3.2 glibc build with the native 0.3.3 fat-LTO build. Each total sums the median times to load, update, move, filter and restore a 1,000-row list.

| Framework | 0.3.2 total | 0.3.3 total | Time change |
| --- | ---: | ---: | ---: |
| React | 309.29 ms | 194.16 ms | -37.2% |
| Preact | 312.62 ms | 189.93 ms | -39.2% |
| Vue | 195.71 ms | 125.93 ms | -35.7% |
| Svelte | 141.92 ms | 109.18 ms | -23.1% |

Excluding the initial load, Svelte's four interactions fell from 60.05 ms to 31.63 ms (-47.3%). Moving rows showed the largest speedup.

| Selected operation | 0.3.2 | 0.3.3 | Speedup |
| --- | ---: | ---: | ---: |
| React move | 60.13 ms | 29.93 ms | 2.01× |
| React restore | 65.53 ms | 31.00 ms | 2.11× |
| Preact filter | 44.41 ms | 23.32 ms | 1.90× |
| Preact restore | 75.75 ms | 39.76 ms | 1.91× |
| Vue move | 35.35 ms | 17.92 ms | 1.97× |
| Vue restore | 41.73 ms | 21.16 ms | 1.97× |
| Svelte move | 9.98 ms | 2.65 ms | 3.76× |
| Svelte filter | 11.76 ms | 4.84 ms | 2.43× |

### Crowser 0.3.3 vs Blood 0.1.14

These Linux x64 timings use the native fat-LTO build. Times list Crowser first. Ratios divide Blood's time by Crowser's, so values above 1× favor Crowser. The WPT comparison uses Blood 0.1.12.

Crowser won **23 of 24 comparable CLI and HTTP jobs** in 20 runs of [`bench/compare.py`](bench/compare.py), with one statistical tie and no losses. CLI Fetch HTML over loopback tied at 4.379 vs 4.424 ms. All 12 comparable HTTP jobs were 1.34×–10.18× faster. Both PDF jobs also took less time (CLI 6.413 vs 10.276 ms, HTTP 1.419 vs 1.996 ms). Their outputs differed, so the win count excludes them.

Crowser won **6 of 9 heavy JavaScript and DOM interactions** over 20 balanced rounds. The other three ratios ranged from 0.92× to 0.96×.

| Interaction | Blood time / Crowser time |
| --- | ---: |
| Parse and aggregate 10,000 objects | 2.08× |
| Build, filter and sort 10,000 records | 1.41× |
| Parse and lay out a 1,000-row template | 1.16× |
| Restyle and measure 1,000 rows | 1.16× |
| Repaint and capture 300 tiles | 1.13× |
| Update 100 of 1,000 live rows | 1.03× |

Blood was faster on **19 of 20 framework tasks** with 1,000 rows over 12 balanced rounds. Crowser led on Svelte move (2.59 vs 3.74 ms, 1.44×). The gap narrowed on Vue update (0.94×), Svelte filter (0.92×), React move (0.90×), Svelte update (0.87×), Preact update (0.85×) and React update (0.84×).

### Historical 0.3.2 timings and memory

The [paired release comparison](bench/js/0.3.2/PAIRED.md) used the same 1,000-row applications on 0.3.1 and 0.3.2. Of 20 operations, 16 were faster and four were inconclusive. The table shows the update of 100 rows in each application. Times are medians in milliseconds from 12 pairs.

| Framework | 0.3.1 | 0.3.2 | Time reduction |
| --- | ---: | ---: | ---: |
| React | 245.53 | 143.78 | 41.4% |
| Preact | 194.86 | 132.72 | 31.9% |
| Vue | 117.85 | 97.01 | 17.7% |
| Svelte | 32.15 | 20.28 | 36.9% |

In [nine other paired actions](bench/js/0.3.2/PAIRED-INTERACTIONS.md), JSON aggregation improved. Creating a list, replacing a template and updating live rows took longer. Five results were inconclusive.

The [three-browser study](bench/js/0.3.2/current/README.md) used Blood 0.1.12 and local Chrome 151. Both controls were faster on all 20 framework operations. Crowser passed all 92 application checks. Each control passed 91. The [historical timing series](bench/js/0.3.2/README.md) uses Blood 0.1.1.

[Process-tree memory](bench/js/0.3.2/current/PROCESS-MEMORY.md) was lower than Chrome on all six workloads and lower than Blood on the two list workloads. Compared with 0.3.1, [resident memory](bench/js/0.3.2/MEMORY.md) fell 39.4% on list creation and 48.1% on template replacement. It rose 1.2–3.1% on the four frameworks. These measurements are specific to the Linux x64 test machine.

<details>
<summary>Previous releases and the 50,743-file benchmark</summary>

## Crowser 0.3.1

[Download 0.3.1](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.1) for x64 or ARM64 on Windows, macOS, Linux glibc, Linux musl and Android. The [packaging guide](packaging/README.md) explains the checksums, architectures and CLI requirements.

- **JavaScript and rendering** reuse unchanged DOM values and shaped text, reduce work in numeric loops and support asynchronous array construction. The CLI returns large JavaScript results intact, including thousands of rows in one call.
- **Browser APIs** include ephemeral IndexedDB, live stylesheet imports, form event constructors, workers, text modules and contextual scripts. This release fixes relative URL edits, pending import visibility, non-HTML slot styling and baseline alignment in table cells.
- **Automation** includes eleven page commands, a local HTTP service, isolated script worlds, network interception, downloads, tracing and explicit local file access. Crowser reports its own name.

See the [engine guide](ENGINE.md), [capabilities and limits](COVERAGE.md), [test instructions](TESTING.md), [plan](PLAN.md) and [work log](WORKLOG.md).

### Verified release packages

Both Windows x64 and Linux musl x64 returned all [27 JavaScript results and 12,000 checked rows](bench/js/0.3.1/PORTABLE.md) and matched 921,600 pixels across three repaints. Linux musl passed all 49 upstream smoke cases, 356 of 360 [controller checks](bench/dev/0.3.1-musl-protocol.json) by default and 359 with local files enabled. The [focused CSS check](bench/wpt/0.3.1/portable-css.csv) passed 19 of 32 files including the two image interpolation cases that timed out in the dev.17 debug build.

The [Linux musl x64 download](bench/wpt/0.3.1/MUSL.md) completed the 50,743-file WPT selection. It passed 16,633 functional files, 19,384 visual references and 1,681 crash checks. The large SVG filter case exceeded the test budget on both the original attempt and a separate single-worker run. The CPU-specific build has its own results.

### WPT files and subtests

The [full comparison inventory](bench/wpt/dashboard/README.md) matches all **130,328 URLs** of [Chrome stable run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) to the same source revision. Chrome reported **2,286,038 named subtests**. Crowser and Blood use separate local results. The release results below cover the older selection.

The [50,743-ID comparison](tests/wpt/README.md) follows Blood’s directory selection and exclusions. It covers 21,686 functional test pages, 27,375 visual comparisons and 1,682 crash checks. Multiple URLs can come from one source file.

The Linux musl release passed **1,554,071 of 1,606,669 reported functional subtests**. The encoding directory contributed 1,152,453 of those reports. The [subtest breakdown](bench/wpt/0.3.1/SUBTESTS-MUSL.md) explains why each browser reported a different total and how missing results affect comparisons. A single failed subtest makes its whole file a miss.

The [CPU-specific 0.3.1 build](bench/wpt/0.3.1/RECHECK.md) passed 16,610 functional pages, 19,384 visual comparisons and 1,681 crash checks. Compared with the repeated runs of Blood 0.1.1 and Chrome 151, Crowser led Blood by 1,744 functional pages and trailed Chrome by 2,113. See the [subtest counts](bench/wpt/0.3.1/SUBTESTS.md), [specific gaps](bench/wpt/0.3.1/COVERAGE.md), [repeated losses](bench/wpt/0.3.1/REGRESSIONS.md) and [separate IndexedDB results](bench/wpt/0.3.1/indexed-db/README.md).

The same build completed [92 application checks](bench/js/0.3.1/README.md). The [memory measurements](bench/js/0.3.1/MEMORY.md) show how repeated list replacements affect resident memory. [Repeated interactions](bench/js/0.3.1/REPEAT.md) and [DevTools timings](bench/dev/0.3.1-cdp-latency.md) use separate workloads.

## Measurements leading up to 0.3.1

The [comparison with Blood and Chrome](bench/0.3.1-dev.16.md) covers dev.16. The [CSS follow-up](bench/wpt/0.3.1-dev.17-focused/README.md) covers the subsequent changes included in 0.3.1. Its six recovered files stay separate from the earlier full run.

[All nine heavy interactions improved over 0.3.0](bench/js/0.3.1-dev.16/PAIRED-0.3.0.md) in 48 direct pairs. Restyling 1,000 rows fell from 18.09 to 3.78 ms and updating 100 rows from 11.97 to 2.68 ms. In [two three-browser trials](bench/js/0.3.1-dev.16/REPEAT.md), Crowser led Blood on JSON aggregation and record processing and led Chrome on five of nine interactions. Both controls led all [20 framework operations](bench/js/0.3.1-dev.16/FRAMEWORKS.md). See [all sprint measurements](bench/js/SPRINT.md).

The [dev.16 WPT results](bench/wpt/0.3.1-dev.16/RECHECK.md) covered 50,743 files. Crowser passed 16,628 functional files, 19,384 visual references and all 1,682 crash checks. [Coverage by file](bench/wpt/0.3.1-dev.16/SPRINT.md) still shows 3,980 misses against Blood and 8,194 against Chrome. Crowser won the [24 comparable CLI and HTTP measurements](bench/dev/0.3.1-dev.16-repeat.md) against Blood.

## Earlier 0.3.0 release results

### Web Platform Tests

The [0.3.0 release source](https://github.com/adybag14-cyber/Crowser/tree/4865f40ccf38f4ac743affdcefbc20fcd239fff4) gained **931 functional and 562 visual passes** over dev.135. Crowser leads Blood in both groups. It still misses 3,349 functional and 5,279 visual files that Chrome passes.

| Group | Files | Crowser 0.3.0 | Blood 0.1.1 | Chrome 151 | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional | 21,686 | 16,390 | 14,866 | 18,723 | +1,524 |
| Visual | 27,375 | 19,160 | 17,768 | 23,530 | +1,392 |
| Crash checks | 1,682 | 1,682 | 1,682 | 1,639 | 0 |

These [fresh runs](bench/wpt/0.3.0/RECHECK.md) use the same 50,743 IDs on Linux x64. A functional file needs a successful harness and all reported subtests passing. Each engine renders both sides of its visual comparisons. Crash checks require a capture to finish within budget. Removing all files with a white-only match in any engine leaves Crowser ahead of Blood by 1,253 visual passes. See the [method and limits](tests/wpt/README.md).

[Search the results offline](bench/wpt/0.3.0/explore.html) by opening the downloaded file in a modern browser. Compare the [archived controls](bench/wpt/0.3.0/README.md), [repeat of lost passes](bench/wpt/0.3.0/REGRESSIONS.md) and [progress by release](bench/wpt/PROGRESS.md). Repeat passes never replace original failures.

The [Linux musl x64 download](bench/wpt/0.3.0/MUSL.md) separately passed 16,388 functional files, 19,159 visual references and 1,681 crash checks. The SVG filter capture that missed the deadline also failed on its isolated repeat.

### Browser clients

Crowser passed **356 of 360** upstream client cases by default, up from 305 in dev.135. Blood passed 345 and Chrome passed 359. Crowser reached 359 with `--allow-local-files` in the isolated lab. The remaining case expects Chrome branding. Chrome and Crowser missed different files in that configuration. The [controller report](bench/dev/CONTROLLER.md) lists each result and separates the two access policies.

### Linux x64 performance

On an Intel Core i9-10980HK, Crowser won **24 of 24 comparable CLI and HTTP jobs** in the [post-sprint timing repeat](bench/dev/0.3.0-recheck.md). The first [1,000-pair trial](bench/dev/0.3.0-repeat.md) gave Crowser 23 wins, with Markdown startup inconclusive. Neither PDF job has equivalent output, so both are unranked.

| Crowser build | Pairs per job | Faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| [Native CPU](bench/dev/0.3.0.md) | 100 | 21 | 0 | 3 |
| [Native CPU, first trial](bench/dev/0.3.0-repeat.md) | 1,000 | 23 | 0 | 1 |
| [Native CPU, repeat](bench/dev/0.3.0-recheck.md) | 1,000 | 24 | 0 | 0 |
| [Linux glibc download](bench/dev/0.3.0-portable.md) | 100 | 23 | 0 | 1 |
| [Linux musl download](bench/dev/0.3.0-portable.md) | 100 | 24 | 0 | 0 |

Fetching HTML from loopback in a new process took 5.155 ms for Crowser and 6.578 ms for Blood in the first 1,000-pair run. The repeat measured 5.096 and 6.470 ms respectively. That job had favored Blood in dev.135. A [separate 5,000-pair follow-up](bench/dev/0.3.0-markdown.md) on Markdown startup favored Crowser by a smaller margin.

In the [three-way DevTools study](bench/dev/0.3.0-cdp-latency.md), Crowser was faster than Chrome on all eight operations and faster than Blood on one. Blood led on the other seven. The [second trial](bench/dev/0.3.0-recheck.md) confirmed all eight advantages over Chrome and seven losses to Blood. Expression evaluation was inconclusive against Blood. Each set of 300 rounds measured local navigation, JS, DOM, layout and screenshot operations with persistent connections. These results describe those workloads on one machine.

</details>

<details>
<summary>Earlier stable releases and 0.2.2 validation</summary>

0.2.2 fixes repeated constructor access inside loops, defers more browser setup, corrects editing inheritance and uses mimalloc on Linux. The downloadable archives include earlier measurements for reference. Current reports live on the [port branch](https://github.com/adybag14-cyber/Crowser/tree/port/rust-browser/bench).

0.2.1 added local and same-origin web fonts in captures, CSS imports, partial CSS Typed OM, matrix and point geometry, and deferred loading of script interfaces. The [coverage notes](COVERAGE.md) describe the supported subset.

0.2.0 added a 2D offscreen canvas in pages and dedicated workers, same-origin frame snapshots, an optional local certificate authority bundle and changes to loading, visibility checks and encoding. Set `CROWSER_EXTRA_CA_CERTS` to the path of a trusted PEM file before starting the browser to extend its root store. See [the engine notes](vendor/README.md) and [the Web Platform Tests comparison method](tests/wpt/README.md).

### Validation

Crowser 0.2.2 matched the released Blood CLI on all 364 extraction inputs. The full set of CDP, Puppeteer and Playwright checks passed 222 of 360 cases with Crowser and 345 with Blood. Review the [individual outcomes](bench/protocol-results.json) for the operations you rely on. The [coverage notes](COVERAGE.md) also describe JavaScript, graphics and isolation limits.

### 0.2.2 speed against Blood Browser 0.1.1

The native Linux x64 build led on **23 of 24 comparable jobs** in a 1,000-pair repeat on this machine. The one inconclusive result was a fresh CLI fetching HTML over loopback. The measured medians were 5.960 ms for Crowser and 5.993 ms for Blood. The 95% interval for the ratio was 0.979–1.033.

Each cell below shows **Crowser wins / Blood wins / inconclusive** out of 12 comparable jobs. The initial trial used 100 measured pairs per job. A separate repeat ran every native job with 1,000 pairs after four comparisons were inconclusive. PDF is timed separately because the two programs produce different documents.

| Linux x64 build | Pairs per job | Fresh CLI | Resident HTTP |
| --- | ---: | ---: | ---: |
| [Local, native CPU](bench/RESULTS.md) | 100 | 9 / 0 / 3 | 11 / 0 / 1 |
| [Local, native CPU repeat](bench/REPLICATION.md) | 1,000 | 11 / 0 / 1 | 12 / 0 / 0 |
| [Download, glibc](bench/GNU.md) | 100 | 6 / 0 / 6 | 10 / 0 / 2 |
| [Download, static musl](bench/PORTABLE.md) | 100 | 12 / 0 / 0 | 8 / 0 / 4 |

The previous release trailed Blood on the resident 200-node JS job. Crowser led in both native 0.2.2 trials. In the larger run the median was 3.941 ms versus 4.758 ms. The [five-burst memory check](bench/memory/README.md) also shows a cost. Four native page workers retained 63.4 MiB after the bursts, versus 37.4 MiB on 0.2.1. Results are specific to these inputs, machine and compiler settings.

### 0.2.2 standards coverage

Crowser is well below Chromium on functional and visual coverage. The [paired WPT report](bench/wpt/README.md) uses Blood’s pinned selection of 50,743 files, including every error and timeout. This is a local subset of Web Platform Tests.

| Group | Crowser 0.2.2 | Blood 0.1.1 | Chromium |
| --- | ---: | ---: | ---: |
| Functional | 8,005 / 21,686 (36.9%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual | 9,984 / 27,375 (36.5%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,676 / 1,682 (99.6%) | 1,682 (100%) | 1,641 (97.6%) |

Crash checks only require an image. Visual matches include entirely white pages. Compared to 0.2.1, the port gained 200 functional passes overall, had identical visual passes and lost one crash pass. It matched Chromium's 292 passes on the 298 WOFF2 visual tests, with 291 of the same files passing. See [the directory results](bench/wpt/0.2.2/summary.json) and [a changed rendering example](tests/wpt/README.md#checking-a-changed-visual-result).

</details>

## Build

Use Rust 1.99 and a native C/C++ toolchain. Run Cargo from the repository directory so it reads [the CPU setting](.cargo/config.toml).

```sh
cargo build --locked --release -j 2
./target/release/crowser version
```

On Windows with MinGW-w64 installed and its `bin` directory first in PATH, use a matching Rust host toolchain.

```powershell
rustup toolchain install 1.99.1-x86_64-pc-windows-gnu --profile minimal
cargo +1.99.1-x86_64-pc-windows-gnu build --locked --release --jobs 2
.\target\release\crowser.exe version
```

The [release profile](Cargo.toml) uses optimisation level 3, fat LTO, one codegen unit and aborting panics. `target-cpu=native` enables instructions on the build CPU. Rebuild for another machine if its CPU features differ. The final link is expensive. For development use `cargo build`.

## Read a page

The examples below use `crowser` on PATH. Substitute the binary path above to run from the checkout.

```sh
crowser markdown --html '<h1>Shop</h1><p>New <b>tea</b></p>'
crowser render --outputs html,text,markdown --html '<h1>Draft</h1>' \
  --selector h1 --actions '[{"evaluate":"document.querySelector(\"h1\").textContent=\"Final\""}]'
crowser extract https://shop.example/ --html '<li><a href="/mint">Mint</a><b>4</b></li>' \
  --spec '{"items":{"selector":"li","all":true,"fields":{"name":"a","price":{"selector":"b","type":"number"},"url":{"selector":"a","attr":"href","absolute":true}}}}'
crowser eval --html '<title>Menu</title>' --script 'Promise.resolve(document.title)'
crowser text -j 2 data:text/plain,North data:text/plain,South
```

| Command | Output |
| --- | --- |
| `html`, `text`, `markdown` | Serialised DOM, visible text or Markdown |
| `links`, `metadata` | Destinations, page metadata, JSON-LD and microdata |
| `tables` | Expanded rows as JSON or `--format csv` |
| `extract` | Nested fields selected by CSS, with attribute, regex and numeric conversions |
| `eval`, `evaluate` | JSON result of the caller’s page script |
| `screenshot`, `pdf` | PNG, JPEG or a paginated PDF |
| `render` | Multiple outputs from one document, with the optional data script last |

Use `--json` to wrap the output with its URL, status, title and notes. `--timings` adds microsecond stage measurements. Multiple URLs give ordered JSON Lines, or use `-o 'page-{n}.html'` to write one file per input. See `crowser help`, `crowser reference` and `crowser serve --help`.

## Capture

Crowser 0.3.3 uses installed fonts when the page and the bundled typefaces lack a glyph. This covers live viewport and MCP screenshots, including pages opened with web fonts blocked. On a minimal host, install a font for the script or point `CROWSER_FONT_DIR` to trusted font directories before starting the browser. See [font checks and configuration](TESTING.md#installed-typefaces-and-language-coverage).

```sh
crowser screenshot --html '<h1>Menu</h1>' --viewport 800x480 --scale 2 -o menu.png
crowser screenshot --html '<article>Mint</article>' --selector article --format jpeg -o mint.jpg
crowser pdf --html '<h1>Receipt</h1><p>Mint £4</p>' --paper A4 --header-footer -o receipt.pdf
```

### Local Windows demo

From the checkout, run the built-in [tea counter](examples/shop.html) through two button clicks and capture the resulting document.

```powershell
$page = [Uri]::new((Resolve-Path .\examples\shop.html).Path).AbsoluteUri
$actions = '[{"click":"#add"},{"click":"#add"}]'
.\target\release\crowser.exe text $page --actions $actions --selector '#count'
.\target\release\crowser.exe screenshot $page --actions $actions --viewport 640x420 -o shop.png
```

Both the returned text and the screenshot should show `2 cups`.

## Automate

Start one of these modes at a time or give each a distinct `--port`.

```sh
crowser serve --workers 4
crowser serve --cdp --webdriver
crowser mcp --tools goto,tree,markdown,screenshot
crowser serve --mcp
```

For HTTP jobs, send a request to the first mode. The service provides `/ready`, `/health`, `/metrics` and `/openapi.json`.

```sh
curl -sS http://127.0.0.1:9222/v1/text -H 'Content-Type: application/json' \
  -d '{"html":"<p>Tea</p>","json":true}'
```

For Playwright, connect to the CDP mode. The client is the only part of this example that needs Node.

```js
import { chromium } from 'playwright-core';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = await browser.newPage();
await page.goto('data:text/html,<title>Menu</title><h1>Mint</h1>');
console.log(await page.title());
await page.screenshot({path: 'mint.png'});
await browser.close();
```

Puppeteer can use `connect({browserURL:'http://127.0.0.1:9222'})`. Selenium can use `webdriver.Remote` with Chrome options against the WebDriver endpoint. The [client tests](tests/clients.mjs) and [Selenium example](tests/selenium_client.py) show the actual operations checked.

Saved scripts run as async function bodies in a separate JS environment. They see the `page` tools. Only code passed to `page.evaluate` runs inside the document.

```sh
crowser run examples/read.js
crowser agent --no-llm --task '!6 * 7'
```

`agent` also accepts slash commands interactively. To use a model, choose `--provider` and `--model` explicitly. The model receives the prompt and tool results. Model-selected actions are restricted by default. Only enable `--allow-actions` on trusted jobs. Custom provider URLs use `CROWSER_AGENT_API_KEY` so they do not inherit another service’s key.

## Boundaries

Treat this as experimental browser software. Run untrusted input in a disposable environment without personal data, credentials or access to a sensitive network. Keep the server on loopback. HTTP and WebSockets are plaintext. Set `CROWSER_TOKEN` or use `--token-file` for authentication. An authenticated listener denies private destinations by default. MCP and agent traffic require an explicit `--allow-private-networks` for local sites. Use that flag only for trusted fixtures.

CLI pages can read local files. HTTP page jobs cannot. Browser process limits and the current isolation model are described in [COVERAGE.md](COVERAGE.md). See [NOTICE.md](NOTICE.md) for the upstream licence, adapted material and dependencies.
