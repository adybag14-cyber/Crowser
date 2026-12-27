# Independent engine WPT results

Tested [Crowser 0.3.0-dev.79](https://github.com/adybag14-cyber/Crowser/commit/99d1992571c1c32c6c57a716f6a8b377a26e9191) on Linux x64 against Crowser 0.3.0-dev.72, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.72 | 0.3.0-dev.79 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 14,585 (67.3%) | 14,832 (68.4%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 17,056 (62.3%) | 17,068 (62.3%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,680 (99.9%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Blood leads by 51 functional files.** Crowser needs 52 more passes for a strict lead.

The combined goal requires a strict lead on both functional and visual totals. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,409 | 2,460 | -51 | 52 |
| Visual references | 2,740 | 3,440 | -700 | 701 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 250 | 3 | +247 | 14,023 | 4,687 | 2,088 | 809 |
| Visual references | 13 | 1 | +12 | 16,253 | 7,290 | 3,235 | 815 |
| Crash checks | 0 | 0 | +0 | 1,639 | 2 | 2 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,021 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,531,366 passing subtests of 1,604,104 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 504 entirely white passes. Removing those leaves 16,564 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 99d1992 run used the same pinned files, controls, deadlines and worker counts as dev.72. Concurrent activity can affect timing.
- This run includes scroll-state queries, animation events, refresh and opener navigation, system colors, typed CSS and HTML template updates.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.79 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 241 | 241 | +0 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 490 | 491 | +1 | 610 | 619 | 201 |
| xhr | 444 | 351 | 353 | +2 | 357 | 412 | 71 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 16 |
| selection | 104 | 72 | 72 | +0 | 83 | 99 | 28 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 467 | 474 | +7 | 556 | 592 | 132 |
| html/canvas | 3,287 | 3,010 | 3,010 | +0 | 3,058 | 3,044 | 134 |
| html/semantics | 2,099 | 1,310 | 1,375 | +65 | 1,226 | 1,816 | 529 |
| html/syntax | 279 | 201 | 205 | +4 | 260 | 232 | 42 |
| css/css-conditional | 226 | 114 | 149 | +35 | 110 | 194 | 53 |
| css/selectors | 405 | 344 | 344 | +0 | 320 | 371 | 39 |
| css/css-grid | 744 | 433 | 433 | +0 | 329 | 649 | 222 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 214 | 243 | +29 | 245 | 211 | 21 |
| css/css-sizing | 260 | 121 | 121 | +0 | 133 | 198 | 88 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 264 | 266 | +2 | 277 | 309 | 54 |
| css/filter-effects | 41 | 18 | 21 | +3 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 45 | 47 | +2 | 42 | 44 | 7 |
| css/css-transforms | 107 | 81 | 81 | +0 | 57 | 102 | 22 |
| css/css-fonts | 173 | 101 | 107 | +6 | 88 | 140 | 40 |
| html/browsers | 804 | 351 | 353 | +2 | 498 | 629 | 323 |
| css/css-anchor-position | 270 | 77 | 78 | +1 | 35 | 251 | 177 |
| html/webappapis | 364 | 213 | 213 | +0 | 281 | 340 | 131 |

### Visual references

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.79 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 24 | 24 | +0 | 15 | 23 | 0 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 164 | 164 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 180 | 180 | +0 | 211 | 294 | 125 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 265 | 265 | +0 | 270 | 321 | 76 |
| css/css-grid | 1,719 | 685 | 685 | +0 | 760 | 958 | 295 |
| css/css-contain | 441 | 312 | 313 | +1 | 292 | 423 | 124 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 322 | 322 | +0 | 424 | 507 | 200 |
| css/CSS2 | 6,258 | 5,338 | 5,338 | +0 | 5,867 | 6,133 | 836 |
| css/css-text | 1,651 | 981 | 981 | +0 | 1,055 | 1,349 | 399 |
| css/filter-effects | 401 | 217 | 217 | +0 | 254 | 360 | 156 |
| css/css-writing-modes | 1,174 | 511 | 511 | +0 | 652 | 1,124 | 622 |
| css/css-backgrounds | 597 | 422 | 425 | +3 | 406 | 485 | 152 |
| css/css-transforms | 796 | 578 | 578 | +0 | 655 | 790 | 214 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 373 | 373 | +0 | 139 | 926 | 568 |
| css/css-view-transitions | 317 | 72 | 72 | +0 | 16 | 298 | 233 |
| css/css-flexbox | 1,021 | 790 | 790 | +0 | 866 | 1,000 | 210 |

## Data

SHA-256 of the native Rust executable is `1ed485a185301dcb153f4d30dfd6bb47ed0587bccd11738d3e7d3f79d65be732`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.72/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
