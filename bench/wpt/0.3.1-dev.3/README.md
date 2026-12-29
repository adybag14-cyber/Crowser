# Independent engine WPT results

Tested [Crowser 0.3.1-dev.3](https://github.com/adybag14-cyber/Crowser/commit/f6e25d58f27e095a257d00ab0ff3a45a90ebaea3) on Linux x64 against Crowser 0.3.1-dev.2, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.1-dev.2 | 0.3.1-dev.3 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 16,403 (75.6%) | 16,450 (75.9%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 19,160 (70.0%) | 19,160 (70.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 1,567 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 3,238 | 1,671 | +1,567 | 0 |
| Visual references | 4,019 | 2,627 | +1,392 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 52 | 5 | +47 | 15,431 | 3,279 | 1,367 | 1,019 |
| Visual references | 0 | 0 | +0 | 18,258 | 5,285 | 2,449 | 902 |
| Crash checks | 0 | 0 | +0 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,740 | 17,629 | 23,415 | +1,111 |
| Remove every ID with an all-white pass in any engine | 26,927 | 18,733 | 17,480 | 23,153 | +1,253 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 15,429 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,552,105 passing subtests of 1,606,745 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 420 entirely white passes. Removing those leaves 18,740 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The native f6e25d5 build covers frame scheduling, script adoption, live viewport capture, CSS changes, line reuse, numeric comparisons and wrapper identity. Later array, bootstrap and generated-content work is outside this snapshot.
- The [second reference measurements](RECHECK.md) use the controls from the 0.3.0 rerun. See [interaction timings](../../js/0.3.1-dev.3/README.md), [framework timings](../../js/0.3.1-dev.3/FRAMEWORKS.md), the [paired diagnostic](../../js/0.3.1-dev.3/PAIRED.md) and [live DevTools measurements](../../dev/0.3.1-dev.3-cdp-latency.md).
- The [repeat of lost passes](REGRESSIONS.md) keeps every original result. Concurrent development can affect deadlines.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.1-dev.2 | 0.3.1-dev.3 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 268 | 268 | +0 | 278 | 306 | 52 |
| streams | 297 | 279 | 279 | +0 | 287 | 250 | 11 |
| fetch | 777 | 555 | 555 | +0 | 610 | 619 | 143 |
| xhr | 444 | 404 | 404 | +0 | 357 | 412 | 26 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 12 |
| selection | 104 | 92 | 92 | +0 | 83 | 99 | 9 |
| eventsource | 111 | 109 | 109 | +0 | 108 | 105 | 2 |
| dom | 653 | 502 | 502 | +0 | 556 | 592 | 104 |
| html/canvas | 3,287 | 3,163 | 3,163 | +0 | 3,058 | 3,044 | 71 |
| html/semantics | 2,099 | 1,567 | 1,598 | +31 | 1,226 | 1,816 | 342 |
| html/syntax | 279 | 209 | 209 | +0 | 260 | 232 | 41 |
| css/css-conditional | 226 | 162 | 162 | +0 | 110 | 194 | 43 |
| css/selectors | 405 | 352 | 352 | +0 | 320 | 371 | 31 |
| css/css-grid | 744 | 532 | 534 | +2 | 329 | 649 | 121 |
| css/css-contain | 112 | 63 | 63 | +0 | 47 | 96 | 37 |
| css/css-typed-om | 340 | 254 | 254 | +0 | 245 | 211 | 12 |
| css/css-sizing | 260 | 141 | 141 | +0 | 133 | 198 | 68 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 298 | 300 | +2 | 277 | 309 | 22 |
| css/filter-effects | 41 | 29 | 29 | +0 | 17 | 38 | 10 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 48 | +1 | 42 | 44 | 6 |
| css/css-transforms | 107 | 80 | 82 | +2 | 57 | 102 | 21 |
| css/css-fonts | 173 | 119 | 120 | +1 | 88 | 140 | 32 |
| html/browsers | 804 | 468 | 468 | +0 | 498 | 629 | 222 |
| html/webappapis | 364 | 239 | 240 | +1 | 281 | 340 | 106 |
| css/css-anchor-position | 270 | 158 | 158 | +0 | 35 | 251 | 100 |
| custom-elements | 217 | 97 | 97 | +0 | 123 | 180 | 91 |

### Visual references

| Directory | Files | 0.3.1-dev.2 | 0.3.1-dev.3 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 206 | 206 | +0 | 211 | 294 | 100 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 790 | 790 | +0 | 760 | 958 | 192 |
| css/css-contain | 441 | 329 | 329 | +0 | 292 | 423 | 108 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 370 | 370 | +0 | 424 | 507 | 152 |
| css/CSS2 | 6,258 | 5,465 | 5,465 | +0 | 5,867 | 6,133 | 710 |
| css/css-text | 1,651 | 1,066 | 1,066 | +0 | 1,055 | 1,349 | 317 |
| css/filter-effects | 401 | 271 | 271 | +0 | 254 | 360 | 106 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 468 | 468 | +0 | 406 | 485 | 112 |
| css/css-transforms | 796 | 671 | 671 | +0 | 655 | 790 | 121 |
| css/css-fonts | 376 | 168 | 168 | +0 | 221 | 311 | 167 |
| css/css-break | 1,098 | 566 | 566 | +0 | 139 | 926 | 367 |
| css/css-overflow | 732 | 207 | 207 | +0 | 236 | 365 | 171 |
| css/css-flexbox | 1,021 | 831 | 831 | +0 | 866 | 1,000 | 171 |

## Data

SHA-256 of the native Rust executable is `490abf53166d4a6574fb6d600c8b3562d10f25fc73d1cb0545bde8fdc9cdba4c`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.1-dev.2/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
