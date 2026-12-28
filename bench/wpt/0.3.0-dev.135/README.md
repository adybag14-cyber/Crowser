# Independent engine WPT results

Tested [Crowser 0.3.0-dev.135](https://github.com/adybag14-cyber/Crowser/commit/6942aa028377f062368e60b0ce3ef07164153718) on Linux x64 against Crowser 0.3.0-dev.133, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.133 | 0.3.0-dev.135 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,460 (71.3%) | 15,459 (71.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,598 (67.9%) | 18,598 (67.9%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 576 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,706 | 2,130 | +576 | 0 |
| Visual references | 3,671 | 2,841 | +830 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 6 | 7 | -1 | 14,585 | 4,125 | 1,787 | 874 |
| Visual references | 0 | 0 | +0 | 17,732 | 5,811 | 2,651 | 866 |
| Crash checks | 0 | 0 | +0 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,160 | 17,629 | 23,415 | +531 |
| Remove every ID with an all-white pass in any engine | 26,909 | 18,156 | 17,466 | 23,136 | +690 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,582 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,545,733 passing subtests of 1,609,999 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 438 entirely white passes. Removing those leaves 18,160 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 6942aa0 run used the same pinned files, controls, deadlines and worker counts as dev.133. Concurrent activity can affect timing.
- The browser limits nesting in dynamic scripts, regular expressions and recursive data traversal, distinguishes computed pseudo-elements from selector patterns and checks link ownership before navigation.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.133 | 0.3.0-dev.135 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 242 | +0 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 505 | 504 | -1 | 610 | 619 | 187 |
| xhr | 444 | 352 | 351 | -1 | 357 | 412 | 73 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 16 |
| selection | 104 | 91 | 91 | +0 | 83 | 99 | 10 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 479 | 479 | +0 | 556 | 592 | 127 |
| html/canvas | 3,287 | 3,061 | 3,061 | +0 | 3,058 | 3,044 | 101 |
| html/semantics | 2,099 | 1,417 | 1,417 | +0 | 1,226 | 1,816 | 490 |
| html/syntax | 279 | 207 | 207 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 159 | 159 | +0 | 110 | 194 | 46 |
| css/selectors | 405 | 345 | 345 | +0 | 320 | 371 | 38 |
| css/css-grid | 744 | 485 | 485 | +0 | 329 | 649 | 170 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 252 | 252 | +0 | 245 | 211 | 14 |
| css/css-sizing | 260 | 127 | 127 | +0 | 133 | 198 | 82 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 278 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| css/css-images | 46 | 30 | 30 | +0 | 18 | 33 | 5 |
| css/css-multicol | 96 | 67 | 67 | +0 | 49 | 89 | 23 |
| css/css-break | 47 | 25 | 25 | +0 | 22 | 40 | 15 |
| css/css-highlight-api | 20 | 14 | 14 | +0 | 1 | 13 | 3 |
| css/css-pseudo | 44 | 11 | 11 | +0 | 11 | 27 | 17 |
| css/css-position | 123 | 82 | 82 | +0 | 89 | 112 | 31 |
| css/cssom-view | 233 | 124 | 124 | +0 | 150 | 191 | 72 |
| css/cssom | 270 | 176 | 177 | +1 | 200 | 232 | 64 |
| css/css-ui | 94 | 61 | 61 | +0 | 53 | 65 | 11 |
| css/css-overflow | 151 | 70 | 70 | +0 | 86 | 120 | 53 |
| css/css-anchor-position | 270 | 127 | 127 | +0 | 35 | 251 | 130 |
| css/css-scroll-snap | 138 | 85 | 85 | +0 | 75 | 112 | 29 |
| css/css-values | 279 | 151 | 151 | +0 | 150 | 212 | 70 |
| css/motion | 47 | 40 | 40 | +0 | 13 | 44 | 6 |
| css/css-text-decor | 48 | 43 | 43 | +0 | 31 | 39 | 1 |
| css/css-ruby | 23 | 11 | 11 | +0 | 11 | 15 | 4 |
| css/css-masking | 75 | 51 | 51 | +0 | 25 | 56 | 10 |
| shadow-dom | 148 | 90 | 91 | +1 | 119 | 135 | 53 |
| html/editing | 48 | 17 | 17 | +0 | 30 | 39 | 22 |
| css/css-view-transitions | 161 | 50 | 50 | +0 | 10 | 133 | 92 |
| css/css-animations | 109 | 69 | 69 | +0 | 71 | 96 | 29 |
| css/css-transitions | 111 | 77 | 77 | +0 | 72 | 94 | 21 |
| html/browsers | 804 | 363 | 363 | +0 | 498 | 629 | 315 |
| html/webappapis | 364 | 215 | 215 | +0 | 281 | 340 | 129 |

### Visual references

| Directory | Files | 0.3.0-dev.133 | 0.3.0-dev.135 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 205 | 205 | +0 | 211 | 294 | 100 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 759 | 759 | +0 | 760 | 958 | 222 |
| css/css-contain | 441 | 316 | 316 | +0 | 292 | 423 | 121 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 355 | 355 | +0 | 424 | 507 | 167 |
| css/CSS2 | 6,258 | 5,454 | 5,454 | +0 | 5,867 | 6,133 | 720 |
| css/css-text | 1,651 | 1,062 | 1,062 | +0 | 1,055 | 1,349 | 321 |
| css/filter-effects | 401 | 217 | 217 | +0 | 254 | 360 | 154 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 430 | 430 | +0 | 406 | 485 | 147 |
| css/css-transforms | 796 | 666 | 666 | +0 | 655 | 790 | 126 |
| css/css-fonts | 376 | 167 | 167 | +0 | 221 | 311 | 167 |
| css/css-images | 501 | 394 | 394 | +0 | 195 | 391 | 73 |
| css/css-multicol | 469 | 290 | 290 | +0 | 227 | 459 | 170 |
| css/css-break | 1,098 | 511 | 511 | +0 | 139 | 926 | 422 |
| css/css-highlight-api | 117 | 29 | 29 | +0 | 13 | 100 | 74 |
| css/css-pseudo | 277 | 117 | 117 | +0 | 157 | 245 | 135 |
| css/css-position | 246 | 113 | 113 | +0 | 190 | 241 | 132 |
| css/cssom-view | 11 | 8 | 8 | +0 | 10 | 11 | 3 |
| css/cssom | 9 | 6 | 6 | +0 | 8 | 9 | 3 |
| css/css-ui | 957 | 874 | 874 | +0 | 902 | 921 | 57 |
| css/css-overflow | 732 | 200 | 200 | +0 | 236 | 365 | 177 |
| css/css-anchor-position | 242 | 117 | 117 | +0 | 19 | 212 | 108 |
| css/css-scroll-snap | 26 | 13 | 13 | +0 | 19 | 24 | 11 |
| css/css-values | 229 | 144 | 144 | +0 | 170 | 221 | 84 |
| css/motion | 107 | 79 | 79 | +0 | 7 | 103 | 25 |
| css/css-text-decor | 338 | 239 | 239 | +0 | 131 | 231 | 49 |
| css/css-ruby | 143 | 36 | 36 | +0 | 33 | 65 | 34 |
| css/css-masking | 536 | 343 | 343 | +0 | 331 | 514 | 175 |
| shadow-dom | 25 | 22 | 22 | +0 | 21 | 25 | 3 |
| html/editing | 26 | 18 | 18 | +0 | 22 | 21 | 3 |
| css/css-view-transitions | 317 | 171 | 171 | +0 | 16 | 298 | 137 |
| css/css-animations | 38 | 25 | 25 | +0 | 30 | 34 | 10 |
| css/css-transitions | 6 | 5 | 5 | +0 | 6 | 6 | 1 |
| css/css-flexbox | 1,021 | 808 | 808 | +0 | 866 | 1,000 | 192 |

## Data

SHA-256 of the native Rust executable is `b0c99a0198a9afaeeabef4c536e7f4ae5f0787f674eb05302bb625b60bc4ad8f`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.133/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
