# Independent engine WPT results

Tested [Crowser 0.3.0-dev.112](https://github.com/adybag14-cyber/Crowser/commit/466a5c87b7b92b27f5c90d317d6f76623166106c) on Linux x64 against Crowser 0.3.0-dev.106, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.106 | 0.3.0-dev.112 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,251 (70.3%) | 15,289 (70.5%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,111 (66.2%) | 18,107 (66.1%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,680 (99.9%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 406 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,620 | 2,214 | +406 | 0 |
| Visual references | 3,381 | 3,042 | +339 | 0 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 48 | 10 | +38 | 14,444 | 4,266 | 1,851 | 845 |
| Visual references | 0 | 4 | -4 | 17,297 | 6,246 | 2,836 | 810 |
| Crash checks | 0 | 0 | +0 | 1,639 | 2 | 2 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 17,669 | 17,629 | 23,415 | +40 |
| Remove every ID with an all-white pass in any engine | 26,909 | 17,665 | 17,466 | 23,136 | +199 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,441 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,544,552 passing subtests of 1,609,034 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 438 entirely white passes. Removing those leaves 17,669 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 466a5c8 run used the same pinned files, controls, deadlines and worker counts as dev.106. Concurrent activity can affect timing.
- This run adds DOM root tracking and cloning, keyboard and pointer state, selection and caret APIs, hit testing and SVG geometry.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.112 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 242 | +0 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 491 | 488 | -3 | 610 | 619 | 201 |
| xhr | 444 | 351 | 352 | +1 | 357 | 412 | 72 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 16 |
| selection | 104 | 72 | 91 | +19 | 83 | 99 | 10 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 479 | 479 | +0 | 556 | 592 | 127 |
| html/canvas | 3,287 | 3,010 | 3,010 | +0 | 3,058 | 3,044 | 134 |
| html/semantics | 2,099 | 1,395 | 1,396 | +1 | 1,226 | 1,816 | 510 |
| html/syntax | 279 | 205 | 207 | +2 | 260 | 232 | 42 |
| css/css-conditional | 226 | 159 | 159 | +0 | 110 | 194 | 46 |
| css/selectors | 405 | 345 | 345 | +0 | 320 | 371 | 38 |
| css/css-grid | 744 | 460 | 460 | +0 | 329 | 649 | 195 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 250 | 251 | +1 | 245 | 211 | 14 |
| css/css-sizing | 260 | 126 | 126 | +0 | 133 | 198 | 83 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 278 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 66 | 66 | +0 | 61 | 82 | 17 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| css/css-images | 46 | 30 | 30 | +0 | 18 | 33 | 5 |
| css/css-multicol | 96 | 67 | 67 | +0 | 49 | 89 | 23 |
| css/css-break | 47 | 25 | 25 | +0 | 22 | 40 | 15 |
| css/css-highlight-api | 20 | 14 | 14 | +0 | 1 | 13 | 3 |
| css/css-pseudo | 44 | 11 | 11 | +0 | 11 | 27 | 17 |
| css/css-position | 123 | 82 | 82 | +0 | 89 | 112 | 31 |
| css/cssom-view | 233 | 116 | 123 | +7 | 150 | 191 | 73 |
| css/cssom | 270 | 171 | 177 | +6 | 200 | 232 | 64 |
| css/css-ui | 94 | 61 | 61 | +0 | 53 | 65 | 11 |
| css/css-overflow | 151 | 68 | 70 | +2 | 86 | 120 | 53 |
| css/css-anchor-position | 270 | 127 | 127 | +0 | 35 | 251 | 130 |
| css/css-scroll-snap | 138 | 84 | 84 | +0 | 75 | 112 | 30 |
| css/css-values | 279 | 141 | 141 | +0 | 150 | 212 | 80 |
| css/motion | 47 | 40 | 40 | +0 | 13 | 44 | 6 |
| shadow-dom | 148 | 88 | 90 | +2 | 119 | 135 | 54 |
| html/editing | 48 | 17 | 17 | +0 | 30 | 39 | 22 |
| html/browsers | 804 | 362 | 363 | +1 | 498 | 629 | 315 |
| html/webappapis | 364 | 215 | 215 | +0 | 281 | 340 | 129 |

### Visual references

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.112 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 162 | 162 | +0 | 219 | 195 | 76 |
| html/semantics | 319 | 189 | 189 | +0 | 211 | 294 | 116 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 747 | 747 | +0 | 760 | 958 | 233 |
| css/css-contain | 441 | 315 | 315 | +0 | 292 | 423 | 122 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 349 | 349 | +0 | 424 | 507 | 173 |
| css/CSS2 | 6,258 | 5,437 | 5,437 | +0 | 5,867 | 6,133 | 738 |
| css/css-text | 1,651 | 1,056 | 1,056 | +0 | 1,055 | 1,349 | 327 |
| css/filter-effects | 401 | 217 | 217 | +0 | 254 | 360 | 154 |
| css/css-writing-modes | 1,174 | 690 | 690 | +0 | 652 | 1,124 | 444 |
| css/css-backgrounds | 597 | 430 | 430 | +0 | 406 | 485 | 147 |
| css/css-transforms | 796 | 666 | 666 | +0 | 655 | 790 | 126 |
| css/css-fonts | 376 | 167 | 167 | +0 | 221 | 311 | 167 |
| css/css-images | 501 | 394 | 394 | +0 | 195 | 391 | 73 |
| css/css-multicol | 469 | 289 | 289 | +0 | 227 | 459 | 171 |
| css/css-break | 1,098 | 511 | 511 | +0 | 139 | 926 | 422 |
| css/css-highlight-api | 117 | 31 | 31 | +0 | 13 | 100 | 72 |
| css/css-pseudo | 277 | 116 | 116 | +0 | 157 | 245 | 136 |
| css/css-position | 246 | 113 | 113 | +0 | 190 | 241 | 132 |
| css/cssom-view | 11 | 8 | 8 | +0 | 10 | 11 | 3 |
| css/cssom | 9 | 6 | 6 | +0 | 8 | 9 | 3 |
| css/css-ui | 957 | 874 | 874 | +0 | 902 | 921 | 57 |
| css/css-overflow | 732 | 200 | 198 | -2 | 236 | 365 | 179 |
| css/css-anchor-position | 242 | 117 | 117 | +0 | 19 | 212 | 108 |
| css/css-scroll-snap | 26 | 13 | 13 | +0 | 19 | 24 | 11 |
| css/css-values | 229 | 141 | 141 | +0 | 170 | 221 | 87 |
| css/motion | 107 | 79 | 79 | +0 | 7 | 103 | 25 |
| shadow-dom | 25 | 22 | 22 | +0 | 21 | 25 | 3 |
| html/editing | 26 | 18 | 18 | +0 | 22 | 21 | 3 |
| css/css-view-transitions | 317 | 66 | 66 | +0 | 16 | 298 | 238 |
| css/css-flexbox | 1,021 | 805 | 805 | +0 | 866 | 1,000 | 195 |

## Data

SHA-256 of the native Rust executable is `0c77c6f2c72044317910a6b1366af7a545ca90372630a1104196e062a1fe2f3a`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.106/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
