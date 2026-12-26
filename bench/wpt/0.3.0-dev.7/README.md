# Independent engine WPT results

Tested [Crowser 0.3.0-dev.7](https://github.com/adybag14-cyber/Crowser/commit/96ee92581e4f7afb1767de714f8ff1c06b007a10) on Linux x64 against Crowser 0.3.0-dev.5, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.5 | 0.3.0-dev.7 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 11,052 (51.0%) | 11,610 (53.5%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 12,985 (47.4%) | 13,534 (49.4%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,676 (99.6%) | 1,675 (99.6%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,185 | 4,458 | -3,273 | 3,274 |
| Visual references | 1,614 | 5,848 | -4,234 | 4,235 |
| Crash checks | 0 | 7 | -7 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 567 | 9 | +558 | 11,155 | 7,555 | 3,878 | 455 |
| Visual references | 620 | 71 | +549 | 13,004 | 10,539 | 5,563 | 530 |
| Crash checks | 0 | 1 | -1 | 1,634 | 7 | 7 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,151 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,404,304 passing subtests of 1,546,978 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 594 entirely white passes. Removing those leaves 12,940 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 96ee925 run and ef8747c used 12 functional, eight visual and two crash workers. Timing-sensitive results may vary. The recording includes all errors and timeouts.
- This build includes the history and dialog work, Streams and Fetch integration, XMLHttpRequest documents, anonymous tables, writing modes and positioned layout. Later changes are outside this comparison.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.5 | 0.3.0-dev.7 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,283 | 1,307 | +24 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 74 | 270 | +196 | 287 | 250 | 20 |
| fetch | 777 | 316 | 403 | +87 | 610 | 619 | 270 |
| xhr | 444 | 276 | 315 | +39 | 357 | 412 | 104 |
| websockets | 712 | 461 | 461 | +0 | 536 | 665 | 221 |
| selection | 104 | 30 | 30 | +0 | 83 | 99 | 69 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 405 | 406 | +1 | 556 | 592 | 200 |
| html/canvas | 3,287 | 2,869 | 2,869 | +0 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 711 | 710 | -1 | 1,226 | 1,816 | 1,130 |
| html/syntax | 279 | 196 | 196 | +0 | 260 | 232 | 46 |
| css/css-conditional | 226 | 65 | 70 | +5 | 110 | 194 | 129 |
| css/selectors | 405 | 292 | 292 | +0 | 320 | 371 | 89 |
| css/css-grid | 744 | 284 | 411 | +127 | 329 | 649 | 244 |
| css/CSS2 | 75 | 40 | 41 | +1 | 68 | 72 | 32 |
| css/css-text | 370 | 257 | 257 | +0 | 277 | 309 | 63 |
| css/filter-effects | 41 | 10 | 10 | +0 | 17 | 38 | 28 |
| css/css-writing-modes | 86 | 33 | 54 | +21 | 61 | 82 | 29 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 38 | 38 | +0 | 57 | 102 | 65 |
| css/css-fonts | 173 | 89 | 89 | +0 | 88 | 140 | 58 |
| html/browsers | 804 | 100 | 102 | +2 | 498 | 629 | 528 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |

### Visual references

| Directory | Files | 0.3.0-dev.5 | 0.3.0-dev.7 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 126 | 126 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 135 | 135 | +0 | 211 | 294 | 169 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 144 | 144 | +0 | 136 | 167 | 24 |
| css/selectors | 344 | 225 | 225 | +0 | 270 | 321 | 98 |
| css/css-grid | 1,719 | 603 | 619 | +16 | 760 | 958 | 364 |
| css/CSS2 | 6,258 | 4,300 | 4,484 | +184 | 5,867 | 6,133 | 1,682 |
| css/css-text | 1,651 | 749 | 748 | -1 | 1,055 | 1,349 | 635 |
| css/filter-effects | 401 | 170 | 177 | +7 | 254 | 360 | 193 |
| css/css-writing-modes | 1,174 | 146 | 388 | +242 | 652 | 1,124 | 744 |
| css/css-backgrounds | 597 | 221 | 227 | +6 | 406 | 485 | 296 |
| css/css-transforms | 796 | 402 | 430 | +28 | 655 | 790 | 361 |
| css/css-fonts | 376 | 151 | 151 | +0 | 221 | 311 | 180 |
| css/css-break | 1,098 | 71 | 72 | +1 | 139 | 926 | 856 |
| css/css-multicol | 469 | 106 | 107 | +1 | 227 | 459 | 354 |

## Data

SHA-256 of the native Rust executable is `406a14cf6f02d446a249bdd9986051f505b1c075e699650ee4ccb4207ca9b1e2`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.5/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
