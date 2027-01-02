# Crowser

Crowser is an independent Rust port of [Blood Browser](https://github.com/context-dot-dev/blood-browser) for extracting, automating and capturing web pages. The CLI, HTTP service and automation endpoints run in one native program. Chromium and Blood are separate test controls. Neither is required at runtime.

[Download 0.3.4](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.4) · [Full WPT comparison](#full-wpt-comparison) · [Build](#build) · [Read a page](#read-a-page) · [Capture](#capture) · [Automate](#automate)

## Crowser 0.3.4

### Downloads

Choose the [0.3.4 archive](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.4) for your operating system and processor.

| Platform | x64 | ARM64 |
| --- | --- | --- |
| Windows | [x64 zip](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-windows-x64.zip) | [arm64 zip](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-windows-arm64.zip) |
| macOS | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-macos-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-macos-arm64.tar.gz) |
| Linux glibc | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-linux-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-linux-arm64.tar.gz) |
| Linux musl | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-linux-musl-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-linux-musl-arm64.tar.gz) |
| Android CLI | [x64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-android-x64.tar.gz) | [arm64 tar.gz](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-android-arm64.tar.gz) |

Verify the archive against [SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/SHA256SUMS). Extract it and run `./crowser version` or `.\crowser.exe version`. The [packaging guide](packaging/README.md) covers system requirements and verification. Android builds are command-line programs for API 26 and later. Use trusted inputs in isolation and read the [boundaries](#boundaries) before enabling remote control.

The [release checks](packaging/README.md#034-release-evidence) use `packaging/verify.py` and `packaging/check_upload.py` to verify all ten platform archives. They include native Mac and Android Bionic runtime checks.

### What changed

- Crowser can measure simple blocks from their computed CSS before it shapes their text. Requests for inline fragments, scrolling, hit testing and painting still use full layout.
- The Rust JavaScript engine defers creating eligible `arguments` objects and avoids copies when testing a property or a captured variable. The Linux x86-64 JIT also groups call arguments and uses shorter instruction encodings. Changes to getters, prototypes and live collections still take effect.
- A new idle timeout prevents the browser from reusing stale HTTP and HTTPS connections after long JavaScript tasks.
- Same-origin frames now expose the live iterator for an element’s attributes and respect custom iterators.
- The [0.3.3 downloads](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.3) now include all ten original archives and their checksum file. [Package records](bench/dev/0.3.3-downloads.json) identify the exact build per platform.

[Engine guide](ENGINE.md) · [Capabilities and limits](COVERAGE.md) · [Testing](TESTING.md) · [Plan](PLAN.md) · [Work log](WORKLOG.md)

## Full WPT comparison

Crowser 0.3.4 passed **101,326 of 130,328 complete URLs** and **2,162,259 of 2,286,038 named subtests**. The comparison uses every URL in [Chrome stable run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) at [WPT revision 9aa0ce3053](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b). Crowser and [Blood Browser 0.1.14](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.14) ran locally on Linux x64. The reference is Chrome 159.0.8154.112. These local results have not been submitted to wpt.fyi.

### Named subtests passed

| Group | Checks | Crowser 0.3.4 | Blood 0.1.14 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| Browser functionality | 2,220,602 | 2,098,239 | 1,612,037 | 2,157,780 |
| JavaScript (Test262) | 54,173 | 53,466 | 53,249 | 52,698 |
| WebDriver | 10,878 | 10,169 | 10,103 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| **Total** | 2,286,038 | 2,162,259 | 1,675,389 | 2,221,027 |
| Pass rate | | 94.59% | 73.29% | 97.16% |

A check matches by URL, exact name and occurrence. A missing check earns zero. Passing checks still count when another check on the same page fails. Screen, print and crash tests have URL results only.

| Browser | Matched names | Missing names | Extra local names | Passes on shared names |
| --- | ---: | ---: | ---: | ---: |
| Crowser 0.3.4 | 2,270,969 | 15,069 | 3,996 | 1,790,971 |
| Blood 0.1.14 | 1,880,988 | 405,050 | 3,192 | 1,673,204 |
| Chrome 159 | 2,286,038 | 0 | 0 | 1,822,138 |

All three reported 1,877,524 matching checks. Crowser passed **117,767 more than Blood** on that shared set. The full results include all 2,286,038 Chrome names.

### Complete URLs passed

| Group | URLs | Crowser 0.3.4 | Blood 0.1.14 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| Browser functionality | 41,914 | 24,004 | 21,159 | 34,931 |
| JavaScript (Test262) | 54,174 | 53,467 | 53,250 | 52,698 |
| Screen references | 30,460 | 20,521 | 19,300 | 26,060 |
| Crash checks | 2,285 | 2,281 | 2,279 | 2,241 |
| Print references | 467 | 265 | 227 | 419 |
| WebDriver | 727 | 489 | 521 | 548 |
| Accessibility | 301 | 299 | 0 | 251 |
| **Total** | 130,328 | 101,326 | 96,736 | 117,148 |
| Pass rate | | 77.75% | 74.23% | 89.89% |

A harness or protocol page passes if the harness succeeds, at least one check runs, and every reported check passes. Reference and crash tests use the page verdict. Errors, skips and timeouts remain in the totals.

Crowser passed 4,590 more URLs than Blood. It still missed 6,083 URLs that Blood passed and 19,463 that Chrome passed. The [change from 0.3.3](bench/wpt/0.3.4/CHANGES.md) includes 150 newly passing URLs, 45 lost passes, 3,276 newly passing named checks and 160 lost named passes. Crowser led Blood in six of seven URL groups. Blood led by 32 in WebDriver. The [older report](bench/wpt/0.3.3/README.md) used Blood 0.1.12.

### Limits and repeatability

Blood hit its wait limit on many large encoding pages. In a [separate check](bench/wpt/0.3.4/ENCODING.md), the runner selected the same 240 encoding URLs by hash for both browsers. Lower concurrency changed the pass count. The original full run remains unchanged.

| Browser | 10 workers, URLs | 2 workers, URLs | 10 workers, named passes | 2 workers, named passes |
| --- | ---: | ---: | ---: | ---: |
| Crowser 0.3.4 | 236 | 236 | 201,420 | 201,420 |
| Blood 0.1.14 | 175 | 206 | 140,235 | 171,235 |

The encoding directory accounts for 1,152,490 named checks. Across all other directories, Crowser passed **1,009,802**, Blood **845,195** and Chrome **1,068,833** of the remaining 1,133,548. The nine [Test262 losses](bench/wpt/0.3.4/DEADLINES.md) hit the 13-second deadline. All nine passed in a separate one-worker check with the original deadline. Of the other 36 losses, [15 passed on repeat](bench/wpt/0.3.4/RECHECKS.md). Eight functional and 13 visual tests still missed. On this machine a fresh 0.3.3 build also missed 19 of those 21 URLs. It passed two NodeList cases where 0.3.4 reached the 63-second limit.

As a visual cross-check, excluding all 355 URLs where either local browser passed with an all-white image leaves 30,105 URLs. Crowser passed 20,184 and Blood 19,000.

Both local browsers used ten workers for the direct groups, four for print, three for WebDriver and one for accessibility. Background load varied. Blood’s accessibility run had setup errors, including a missing WebDriver process ID, so the zero measures that test setup. The direct runner lacks an action bridge for testdriver and lacks HTTP/3. See the [inventory guide](bench/wpt/dashboard/README.md) and [full breakdown and limitations](bench/wpt/0.3.4/README.md).

[All individual outcomes](bench/wpt/0.3.4/subtests.jsonl.gz) · [Search instructions](bench/wpt/0.3.4/SUBTESTS.md) · [Every URL](bench/wpt/0.3.4/urls.csv.gz) · [Machine-readable summary](bench/wpt/0.3.4/comparison.json)

Download the [offline viewer](https://github.com/adybag14-cyber/Crowser/raw/refs/heads/main/bench/wpt/0.3.4/explorer.html) and the [matching gzip archive](https://github.com/adybag14-cyber/Crowser/raw/refs/heads/main/bench/wpt/0.3.4/subtests.jsonl.gz). Open the HTML file locally, choose **Load subtest names** and select the archive.

## JavaScript rendering and memory

The [interactive comparison](https://github.com/adybag14-cyber/Crowser/raw/refs/heads/main/bench/js/0.3.4/explorer.html) shows all timings and memory samples. Download the HTML file and open it locally.

The native Linux x64 build ran against Blood 0.1.14 and Chrome for Testing 151. Crowser passed **92/92 application checks**, Blood 91/92 and Chrome 91/92. One scene checks for a WebGL fallback message, so a browser with WebGL can miss that expectation.

| Workload and control | Cases | Lower Crowser median | Crowser faster | Control faster | Inconclusive |
| --- | ---: | ---: | ---: | ---: | ---: |
| Frameworks vs Blood | 20 | 5 | 2 | 13 | 5 |
| Frameworks vs Chrome | 20 | 2 | 1 | 17 | 2 |
| Other interactions vs Blood | 9 | 8 | 5 | 0 | 4 |
| Other interactions vs Chrome | 9 | 8 | 6 | 1 | 2 |
| CLI and HTTP vs Blood | 24 | 24 | 24 | 0 | 0 |

The [0.3.3 baseline on this host](bench/js/0.3.3/README.md) had 2 clear wins over Blood on framework operations, 2 on the other nine interactions and 16 on CLI and HTTP tasks. The framework win count stayed at two. The other counts rose to five and 24.

Blood and Chrome finished the [five operations together](bench/js/0.3.4/current/README.md#all-five-operations) faster in all four frameworks. Crowser’s two clear operation wins over Blood were Preact moves (1.33×) and Svelte moves (2.50×). The [portable Linux musl package](bench/js/0.3.4/linux-musl-x64/README.md) also won two operations against Blood, lost twelve and had six inconclusive results.

A verdict requires the paired 95% bootstrap interval to lie entirely on one side of equality. The framework trials used 12 balanced rounds per workload and the other JavaScript interactions used 48. The [CLI and HTTP tests](bench/dev/0.3.4-cli-http.md) used 30 pairs. Both PDF jobs are listed separately because only page size, count and nonempty content were checked.

In [direct pairs with 0.3.3](bench/js/0.3.4/PAIRED.md), 0.3.4 was faster on 12 of 20 framework operations, slower on 3 and inconclusive on 5. Preact filtering, Vue moves and Svelte filtering took longer. All five React operations improved. The [other nine paired interactions](bench/js/0.3.4/PAIRED-INTERACTIONS.md) had 3 improvements, 0 regressions and 6 inconclusive results.

### Time for the full five-operation sequence

We summed load, update, move, filter and restore within each round and took the median across 12 rounds. The [paired release tests](bench/js/0.3.4/CYCLES.md#separate-five-operation-release-comparison) and [three-browser tests](bench/js/0.3.4/current/README.md#all-five-operations) used different input sequences. Compare within each trial.

| Framework | Paired 0.3.3 ms | Paired 0.3.4 ms | Change | Crowser 0.3.4 ms | Blood 0.1.14 ms | Chrome 151 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| React | 845.81 | 678.37 | -19.8% | 536.795 | 359.993 | 253.513 |
| Preact | 622.92 | 481.52 | -22.7% | 483.483 | 430.672 | 210.527 |
| Vue | 335.59 | 298.26 | -11.1% | 305.300 | 235.216 | 193.397 |
| Svelte | 354.66 | 326.87 | -7.8% | 302.396 | 170.110 | 207.895 |

### Repeated actions on a loaded page

In a separate [32-action test](bench/js/0.3.4/CYCLES.md), each browser updated, moved, filtered and restored the same list eight times after warmup. Crowser 0.3.4 beat 0.3.3 on React, Vue and Svelte. Preact was inconclusive. Against Blood, Crowser was slower on React and Svelte. Preact and Vue were inconclusive. Chrome was faster on all four.

The [24-pair follow-up](bench/js/0.3.4/CYCLES-BLOOD.md) used new inputs for all four frameworks. Blood was faster on React, Vue and Svelte. Preact remained inconclusive. Of the 16 repeated actions, Crowser was faster on three (Preact moves, Preact filtering and Svelte updates), slower on seven and inconclusive on six. The first trial’s lower Vue median for Crowser did not repeat.

| Framework | Crowser 0.3.4 ms | Blood 0.1.14 ms | Blood / Crowser (95% interval) | Faster browser |
| --- | ---: | ---: | ---: | --- |
| React | 2,666.92 | 2,222.75 | 0.833 (0.757–0.892) | Blood |
| Preact | 3,038.94 | 2,899.14 | 0.954 (0.918–1.056) | Inconclusive |
| Vue | 1,471.70 | 1,374.74 | 0.934 (0.882–0.991) | Blood |
| Svelte | 850.15 | 685.99 | 0.807 (0.723–0.844) | Blood |

[Restoring filtered rows](bench/js/0.3.4/CYCLES-BLOOD.md#where-the-time-went) took longer in 94 of 96 paired trials. It accounted for 18.34 of the 21.53 extra seconds Crowser used across the timed actions (85.2%). This identifies the slow step. The timings combine JavaScript, DOM work, geometry reads and the DevTools round trip.

<details>
<summary>All 20 framework operations in milliseconds</summary>

Each workload renders a production build with 1,000 keyed rows. The driver validates every field, the row order and the geometry after each operation. Times are medians including the DevTools round trip. Faster and slower refer to Crowser.

| Framework | Operation | Crowser ms | Blood ms | Chrome ms | vs Blood | vs Chrome |
| --- | --- | ---: | ---: | ---: | --- | --- |
| React | load | 236.17 | 106.07 | 154.20 | slower | slower |
| React | update | 73.26 | 64.95 | 26.07 | slower | slower |
| React | move | 75.22 | 77.18 | 31.99 | unclear | slower |
| React | filter | 50.87 | 39.84 | 19.59 | slower | slower |
| React | restore | 93.62 | 68.36 | 24.15 | slower | slower |
| Preact | load | 137.29 | 100.32 | 112.85 | slower | slower |
| Preact | update | 65.22 | 56.17 | 20.31 | slower | slower |
| Preact | move | 91.07 | 121.48 | 35.51 | faster | slower |
| Preact | filter | 95.78 | 58.54 | 21.42 | slower | slower |
| Preact | restore | 104.76 | 98.67 | 23.16 | unclear | slower |
| Vue | load | 118.90 | 74.94 | 111.50 | slower | unclear |
| Vue | update | 41.09 | 44.95 | 15.30 | unclear | slower |
| Vue | move | 67.73 | 43.31 | 26.69 | slower | slower |
| Vue | filter | 30.49 | 30.15 | 20.39 | unclear | slower |
| Vue | restore | 49.88 | 44.95 | 18.42 | slower | slower |
| Svelte | load | 206.49 | 98.75 | 136.91 | slower | slower |
| Svelte | update | 14.50 | 14.68 | 10.72 | unclear | slower |
| Svelte | move | 5.57 | 13.91 | 17.59 | faster | faster |
| Svelte | filter | 16.05 | 11.57 | 17.70 | slower | unclear |
| Svelte | restore | 60.06 | 32.01 | 22.71 | slower | slower |

[All timing intervals and raw runs](bench/js/0.3.4/current/README.md) · [Application comparison](bench/js/0.3.4/README.md)

</details>

<details>
<summary>Process-tree memory in MiB</summary>

| Workload | 0.3.3 paired | 0.3.4 paired | Change | Crowser 0.3.4 | Blood 0.1.14 | Chrome 151 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mount | 105.02 | 78.14 | -25.6% | 78.88 | 110.61 | 302.24 |
| Template | 101.77 | 77.30 | -24.0% | 77.14 | 108.47 | 286.67 |
| React | 141.01 | 128.10 | -9.2% | 127.87 | 83.25 | 294.43 |
| Preact | 113.67 | 127.38 | +12.1% | 128.74 | 82.64 | 304.81 |
| Vue | 129.25 | 123.38 | -4.5% | 123.76 | 71.38 | 272.42 |
| Svelte | 112.71 | 116.33 | +3.2% | 116.67 | 65.16 | 282.56 |

The paired Crowser runs used a 60-second server keep-alive because 0.3.3 failed to navigate after Preact on the original server. The last three columns use the original settings. Each value is the median final proportional set size across three fresh browser process trees. Crowser used less than 0.3.3 in 4 of six matched workloads and less than Blood in 2 of six standard workloads. Memory after closing the page was higher than 0.3.3 in all six paired workloads.

[Paired memory results](bench/js/0.3.4/MEMORY.md) · [Loaded, peak and closed memory](bench/js/0.3.4/current/PROCESS-MEMORY.md)

</details>

[Linux musl x64 download timings](bench/js/0.3.4/linux-musl-x64/README.md) · [Packaged HTML parser checks](bench/wpt/0.3.4/PARSER.md) · [Full measurements](bench/README.md) · [Benchmark inputs and reproduction](bench/js/README.md) · [0.3.3 baseline](bench/js/0.3.3/README.md)

<details>
<summary>Historical 0.3.3 and 0.3.2 measurements</summary>

The original numbers below come from the [0.3.3 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.3). For comparisons with 0.3.4, use the [fresh 0.3.3 run](bench/js/0.3.3/README.md) with the same compiler settings and controls.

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

</details>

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

Crowser uses installed fonts when the page and the bundled typefaces lack a glyph. This covers live viewport and MCP screenshots, including pages opened with web fonts blocked. On a minimal host, install a font for the script or point `CROWSER_FONT_DIR` to trusted font directories before starting the browser. See [font checks and configuration](TESTING.md#installed-typefaces-and-language-coverage).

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
