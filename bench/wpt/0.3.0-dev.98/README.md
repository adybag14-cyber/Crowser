# Independent engine WPT results

Tested [Crowser 0.3.0-dev.98](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48) on Linux x64 against Crowser 0.3.0-dev.90, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.90 | 0.3.0-dev.98 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,084 (69.6%) | 15,123 (69.7%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 17,520 (64.0%) | 18,010 (65.8%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,680 (99.9%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 240 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,539 | 2,299 | +240 | 0 |
| Visual references | 3,312 | 3,070 | +242 | 0 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 55 | 16 | +39 | 14,285 | 4,425 | 1,935 | 838 |
| Visual references | 543 | 53 | +490 | 17,200 | 6,343 | 2,865 | 810 |
| Crash checks | 0 | 0 | +0 | 1,639 | 2 | 2 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 17,522 | 17,629 | 23,415 | -107 |
| Remove every ID with an all-white pass in any engine | 26,857 | 17,518 | 17,415 | 23,084 | +103 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,283 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,540,727 passing subtests of 1,607,505 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 488 entirely white passes. Removing those leaves 17,522 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 271616b run used the same pinned files, controls, deadlines and worker counts as dev.90. Concurrent activity can affect timing.
- Changes include wrapped columns and fragmentation, text breaks and tabs, SVG transforms, grid and flex positioning, image sets, gradient paint, text ranges, selection and CSS highlights.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.90 | 0.3.0-dev.98 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 242 | +0 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 490 | 490 | +0 | 610 | 619 | 201 |
| xhr | 444 | 351 | 351 | +0 | 357 | 412 | 73 |
| websockets | 712 | 678 | 679 | +1 | 536 | 665 | 16 |
| selection | 104 | 72 | 72 | +0 | 83 | 99 | 28 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 476 | 476 | +0 | 556 | 592 | 130 |
| html/canvas | 3,287 | 3,010 | 3,010 | +0 | 3,058 | 3,044 | 134 |
| html/semantics | 2,099 | 1,394 | 1,396 | +2 | 1,226 | 1,816 | 510 |
| html/syntax | 279 | 205 | 205 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 151 | 151 | +0 | 110 | 194 | 52 |
| css/selectors | 405 | 344 | 345 | +1 | 320 | 371 | 38 |
| css/css-grid | 744 | 444 | 460 | +16 | 329 | 649 | 195 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 249 | 250 | +1 | 245 | 211 | 15 |
| css/css-sizing | 260 | 126 | 126 | +0 | 133 | 198 | 83 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 277 | 278 | +1 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 63 | 63 | +0 | 61 | 82 | 20 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 81 | 81 | +0 | 57 | 102 | 22 |
| css/css-fonts | 173 | 118 | 118 | +0 | 88 | 140 | 34 |
| css/css-images | 46 | 30 | 30 | +0 | 18 | 33 | 5 |
| css/css-multicol | 96 | 58 | 65 | +7 | 49 | 89 | 25 |
| css/css-break | 47 | 26 | 26 | +0 | 22 | 40 | 14 |
| css/css-highlight-api | 20 | 1 | 14 | +13 | 1 | 13 | 3 |
| css/css-pseudo | 44 | 8 | 11 | +3 | 11 | 27 | 17 |
| css/css-position | 123 | 82 | 82 | +0 | 89 | 112 | 31 |
| css/cssom-view | 233 | 97 | 100 | +3 | 150 | 191 | 95 |
| css/cssom | 270 | 162 | 163 | +1 | 200 | 232 | 77 |
| css/css-ui | 94 | 61 | 61 | +0 | 53 | 65 | 11 |
| css/css-overflow | 151 | 51 | 51 | +0 | 86 | 120 | 72 |
| css/css-anchor-position | 270 | 79 | 79 | +0 | 35 | 251 | 176 |
| css/css-scroll-snap | 138 | 83 | 83 | +0 | 75 | 112 | 31 |
| css/css-values | 279 | 133 | 133 | +0 | 150 | 212 | 88 |
| css/motion | 47 | 40 | 40 | +0 | 13 | 44 | 6 |
| html/browsers | 804 | 363 | 363 | +0 | 498 | 629 | 315 |
| html/webappapis | 364 | 214 | 214 | +0 | 281 | 340 | 130 |

### Visual references

| Directory | Files | 0.3.0-dev.90 | 0.3.0-dev.98 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 24 | 15 | -9 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 164 | 162 | -2 | 219 | 195 | 76 |
| html/semantics | 319 | 183 | 182 | -1 | 211 | 294 | 123 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 265 | 267 | +2 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 701 | 747 | +46 | 760 | 958 | 233 |
| css/css-contain | 441 | 314 | 314 | +0 | 292 | 423 | 123 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 349 | 349 | +0 | 424 | 507 | 173 |
| css/CSS2 | 6,258 | 5,433 | 5,437 | +4 | 5,867 | 6,133 | 738 |
| css/css-text | 1,651 | 993 | 1,056 | +63 | 1,055 | 1,349 | 327 |
| css/filter-effects | 401 | 218 | 217 | -1 | 254 | 360 | 154 |
| css/css-writing-modes | 1,174 | 649 | 649 | +0 | 652 | 1,124 | 485 |
| css/css-backgrounds | 597 | 424 | 425 | +1 | 406 | 485 | 152 |
| css/css-transforms | 796 | 579 | 664 | +85 | 655 | 790 | 128 |
| css/css-fonts | 376 | 167 | 167 | +0 | 221 | 311 | 167 |
| css/css-images | 501 | 303 | 394 | +91 | 195 | 391 | 73 |
| css/css-multicol | 469 | 264 | 289 | +25 | 227 | 459 | 171 |
| css/css-break | 1,098 | 377 | 511 | +134 | 139 | 926 | 422 |
| css/css-highlight-api | 117 | 8 | 31 | +23 | 13 | 100 | 72 |
| css/css-pseudo | 277 | 102 | 115 | +13 | 157 | 245 | 137 |
| css/css-position | 246 | 114 | 114 | +0 | 190 | 241 | 131 |
| css/cssom-view | 11 | 8 | 8 | +0 | 10 | 11 | 3 |
| css/cssom | 9 | 6 | 6 | +0 | 8 | 9 | 3 |
| css/css-ui | 957 | 874 | 874 | +0 | 902 | 921 | 57 |
| css/css-overflow | 732 | 200 | 200 | +0 | 236 | 365 | 178 |
| css/css-anchor-position | 242 | 78 | 77 | -1 | 19 | 212 | 147 |
| css/css-scroll-snap | 26 | 13 | 13 | +0 | 19 | 24 | 11 |
| css/css-values | 229 | 140 | 141 | +1 | 170 | 221 | 87 |
| css/motion | 107 | 79 | 79 | +0 | 7 | 103 | 25 |
| css/css-view-transitions | 317 | 66 | 66 | +0 | 16 | 298 | 238 |
| css/css-flexbox | 1,021 | 798 | 801 | +3 | 866 | 1,000 | 199 |

## Data

SHA-256 of the native Rust executable is `d71710e9d02f3c9df48a098728710fd178231c791a65bd8fe438721f29b9f5b2`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.90/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
