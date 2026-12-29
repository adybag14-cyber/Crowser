# Independent engine WPT results

Tested [Crowser 0.3.1-dev.13](https://github.com/adybag14-cyber/Crowser/commit/cbc81213e4fef841010e6808f54c09bc3d52db25) on Linux x64 against Crowser 0.3.1-dev.12, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.1-dev.12 | 0.3.1-dev.13 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 16,555 (76.3%) | 16,543 (76.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 19,373 (70.8%) | 19,373 (70.8%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,681 (99.9%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 1,660 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 3,245 | 1,585 | +1,660 | 0 |
| Visual references | 4,068 | 2,463 | +1,605 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 9 | 21 | -12 | 15,518 | 3,192 | 1,285 | 1,025 |
| Visual references | 0 | 0 | +0 | 18,457 | 5,086 | 2,288 | 916 |
| Crash checks | 1 | 0 | +1 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 19,072 | 17,629 | 23,415 | +1,443 |
| Remove every ID with an all-white pass in any engine | 27,043 | 19,062 | 17,489 | 23,237 | +1,573 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 15,516 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,549,867 passing subtests of 1,602,665 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 301 entirely white passes. Removing those leaves 19,072 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- Native cbc8121 improves DOM text replacement and event bindings, reuses complete line records, preserves XML namespace declarations and corrects the order of observer callbacks and sibling mutations.
- See [repeated controls](RECHECK.md), [same-file coverage](COVERAGE.md), [retries](REGRESSIONS.md), [IndexedDB](indexed-db/README.md), [JavaScript](../../js/0.3.1-dev.13/README.md) and [DevTools](../../dev/0.3.1-dev.13-cdp-latency.md).
- The [round trip diagnostic](../../js/0.3.1-dev.13/ROUND-TRIPS.md) measures the same work in separate requests and one page script.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.1-dev.12 | 0.3.1-dev.13 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 270 | 270 | +0 | 278 | 306 | 51 |
| streams | 297 | 279 | 279 | +0 | 287 | 250 | 11 |
| fetch | 777 | 555 | 553 | -2 | 610 | 619 | 144 |
| xhr | 444 | 404 | 403 | -1 | 357 | 412 | 27 |
| websockets | 712 | 678 | 679 | +1 | 536 | 665 | 12 |
| selection | 104 | 92 | 92 | +0 | 83 | 99 | 9 |
| eventsource | 111 | 109 | 109 | +0 | 108 | 105 | 2 |
| dom | 653 | 512 | 516 | +4 | 556 | 592 | 91 |
| html/canvas | 3,287 | 3,163 | 3,163 | +0 | 3,058 | 3,044 | 71 |
| html/semantics | 2,099 | 1,605 | 1,604 | -1 | 1,226 | 1,816 | 338 |
| html/syntax | 279 | 219 | 220 | +1 | 260 | 232 | 30 |
| css/css-conditional | 226 | 162 | 162 | +0 | 110 | 194 | 43 |
| css/selectors | 405 | 354 | 354 | +0 | 320 | 371 | 29 |
| css/css-grid | 744 | 534 | 534 | +0 | 329 | 649 | 121 |
| css/css-contain | 112 | 63 | 63 | +0 | 47 | 96 | 37 |
| css/css-typed-om | 340 | 254 | 254 | +0 | 245 | 211 | 12 |
| css/css-sizing | 260 | 141 | 141 | +0 | 133 | 198 | 68 |
| css/CSS2 | 75 | 56 | 56 | +0 | 68 | 72 | 17 |
| css/css-text | 370 | 300 | 300 | +0 | 277 | 309 | 22 |
| css/filter-effects | 41 | 29 | 29 | +0 | 17 | 38 | 10 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 48 | 48 | +0 | 42 | 44 | 6 |
| css/css-transforms | 107 | 82 | 82 | +0 | 57 | 102 | 21 |
| css/css-fonts | 173 | 120 | 120 | +0 | 88 | 140 | 32 |
| html/browsers | 804 | 474 | 473 | -1 | 498 | 629 | 216 |
| css/css-anchor-position | 270 | 158 | 158 | +0 | 35 | 251 | 100 |
| html/webappapis | 364 | 256 | 256 | +0 | 281 | 340 | 90 |
| custom-elements | 217 | 99 | 99 | +0 | 123 | 180 | 89 |

### Visual references

| Directory | Files | 0.3.1-dev.12 | 0.3.1-dev.13 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 206 | 206 | +0 | 211 | 294 | 100 |
| html/syntax | 22 | 13 | 13 | +0 | 16 | 22 | 9 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 790 | 790 | +0 | 760 | 958 | 192 |
| css/css-contain | 441 | 340 | 340 | +0 | 292 | 423 | 96 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 370 | 370 | +0 | 424 | 507 | 152 |
| css/CSS2 | 6,258 | 5,605 | 5,605 | +0 | 5,867 | 6,133 | 572 |
| css/css-text | 1,651 | 1,069 | 1,069 | +0 | 1,055 | 1,349 | 314 |
| css/filter-effects | 401 | 271 | 271 | +0 | 254 | 360 | 106 |
| css/css-writing-modes | 1,174 | 841 | 841 | +0 | 652 | 1,124 | 295 |
| css/css-backgrounds | 597 | 485 | 485 | +0 | 406 | 485 | 96 |
| css/css-transforms | 796 | 676 | 676 | +0 | 655 | 790 | 116 |
| css/css-fonts | 376 | 168 | 168 | +0 | 221 | 311 | 167 |
| css/css-break | 1,098 | 567 | 567 | +0 | 139 | 926 | 366 |
| css/css-overflow | 732 | 212 | 212 | +0 | 236 | 365 | 170 |
| css/css-flexbox | 1,021 | 832 | 832 | +0 | 866 | 1,000 | 170 |

## Data

SHA-256 of the native Rust executable is `e34ed3323c5192cce732575860c99f5e40f75033db5a5e424cb84a1faedd2b82`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.1-dev.12/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
