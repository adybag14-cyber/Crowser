# Independent engine WPT results

Tested [Crowser 0.3.0-dev.11](https://github.com/adybag14-cyber/Crowser/commit/79dc2051a15ba1cdf163c63a038b592922aefd7b) on Linux x64 against Crowser 0.3.0-dev.9, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.9 | 0.3.0-dev.11 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 11,884 (54.8%) | 12,150 (56.0%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 14,397 (52.6%) | 14,648 (53.5%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,321 | 4,054 | -2,733 | 2,734 |
| Visual references | 1,640 | 4,760 | -3,120 | 3,121 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 276 | 10 | +266 | 11,607 | 7,103 | 3,545 | 543 |
| Visual references | 265 | 14 | +251 | 14,130 | 9,413 | 4,507 | 518 |
| Crash checks | 0 | 0 | +0 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,603 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,427,988 passing subtests of 1,541,650 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 501 entirely white passes. Removing those leaves 14,147 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 79dc205 run uses 12 functional, eight visual and two crash workers. It has the same per-file deadlines as 88013a9. Scheduling and concurrent builds may affect timeouts.
- This checkpoint combines private HTTP caching, masks, clipping, tile spacing, CSS transitions, animations and scripted keyframes. It predates the direction and stylesheet encoding work.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.9 | 0.3.0-dev.11 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 270 | 270 | +0 | 287 | 250 | 20 |
| fetch | 777 | 410 | 469 | +59 | 610 | 619 | 220 |
| xhr | 444 | 323 | 323 | +0 | 357 | 412 | 96 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 71 | +0 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 411 | 412 | +1 | 556 | 592 | 194 |
| html/canvas | 3,287 | 2,911 | 2,911 | +0 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 773 | 772 | -1 | 1,226 | 1,816 | 1,078 |
| html/syntax | 279 | 196 | 196 | +0 | 260 | 232 | 46 |
| css/css-conditional | 226 | 72 | 75 | +3 | 110 | 194 | 124 |
| css/selectors | 405 | 292 | 292 | +0 | 320 | 371 | 89 |
| css/css-grid | 744 | 399 | 401 | +2 | 329 | 649 | 254 |
| css/css-contain | 112 | 29 | 30 | +1 | 47 | 96 | 68 |
| css/css-typed-om | 340 | 174 | 175 | +1 | 245 | 211 | 68 |
| css/css-sizing | 260 | 94 | 114 | +20 | 133 | 198 | 95 |
| css/CSS2 | 75 | 41 | 48 | +7 | 68 | 72 | 25 |
| css/css-text | 370 | 257 | 264 | +7 | 277 | 309 | 56 |
| css/filter-effects | 41 | 10 | 17 | +7 | 17 | 38 | 21 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 38 | 44 | +6 | 42 | 44 | 9 |
| css/css-transforms | 107 | 38 | 51 | +13 | 57 | 102 | 52 |
| css/css-fonts | 173 | 89 | 100 | +11 | 88 | 140 | 47 |
| html/browsers | 804 | 107 | 107 | +0 | 498 | 629 | 523 |
| css/css-anchor-position | 270 | 21 | 22 | +1 | 35 | 251 | 230 |

### Visual references

| Directory | Files | 0.3.0-dev.9 | 0.3.0-dev.11 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 160 | 160 | +0 | 219 | 195 | 79 |
| html/semantics | 319 | 137 | 137 | +0 | 211 | 294 | 167 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 150 | 150 | +0 | 136 | 167 | 18 |
| css/selectors | 344 | 214 | 214 | +0 | 270 | 321 | 109 |
| css/css-grid | 1,719 | 672 | 672 | +0 | 760 | 958 | 311 |
| css/css-contain | 441 | 298 | 298 | +0 | 292 | 423 | 135 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 247 | 247 | +0 | 424 | 507 | 272 |
| css/CSS2 | 6,258 | 4,871 | 4,915 | +44 | 5,867 | 6,133 | 1,246 |
| css/css-text | 1,651 | 919 | 923 | +4 | 1,055 | 1,349 | 455 |
| css/filter-effects | 401 | 208 | 211 | +3 | 254 | 360 | 160 |
| css/css-writing-modes | 1,174 | 455 | 463 | +8 | 652 | 1,124 | 670 |
| css/css-backgrounds | 597 | 225 | 262 | +37 | 406 | 485 | 263 |
| css/css-transforms | 796 | 504 | 526 | +22 | 655 | 790 | 266 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 80 | 80 | +0 | 139 | 926 | 848 |
| css/css-multicol | 469 | 113 | 113 | +0 | 227 | 459 | 348 |
| css/css-view-transitions | 317 | 5 | 6 | +1 | 16 | 298 | 293 |
| css/css-gaps | 562 | 32 | 32 | +0 | 31 | 304 | 272 |

## Data

SHA-256 of the native Rust executable is `262878dd025494fbf8cb6746926f04e95be5e503bcfb94c3bfa63f7bdc1dd271`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.9/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
