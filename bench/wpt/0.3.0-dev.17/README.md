# Independent engine WPT results

Tested [Crowser 0.3.0-dev.17](https://github.com/adybag14-cyber/Crowser/commit/00ca656d3c53e6422415840ce06ff9f7dd249023) on Linux x64 against Crowser 0.3.0-dev.13, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.13 | 0.3.0-dev.17 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 12,429 (57.3%) | 12,651 (58.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 15,277 (55.8%) | 15,521 (56.7%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,419 | 3,651 | -2,232 | 2,233 |
| Visual references | 1,785 | 4,032 | -2,247 | 2,248 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 259 | 37 | +222 | 12,086 | 6,624 | 3,155 | 565 |
| Visual references | 330 | 86 | +244 | 14,905 | 8,638 | 3,807 | 616 |
| Crash checks | 0 | 0 | +0 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 12,081 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,485,300 passing subtests of 1,585,585 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 500 entirely white passes. Removing those leaves 15,021 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 00ca656 comparison uses 12 functional, eight visual and two crash workers. The file inventory and deadlines match 249d7d1. Background activity can affect timeouts.
- This combines dev.14 through dev.17, including XML, Shadow DOM parts, text metrics, form lists, storage, CSS rule editing, vector fitting, scripts and messaging. Portable builds override the CPU flags and are outside this measurement.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.13 | 0.3.0-dev.17 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 208 | +11 | 278 | 306 | 109 |
| streams | 297 | 270 | 271 | +1 | 287 | 250 | 19 |
| fetch | 777 | 467 | 473 | +6 | 610 | 619 | 216 |
| xhr | 444 | 322 | 323 | +1 | 357 | 412 | 96 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 71 | +0 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 417 | 447 | +30 | 556 | 592 | 159 |
| html/canvas | 3,287 | 2,923 | 2,923 | +0 | 3,058 | 3,044 | 210 |
| html/semantics | 2,099 | 823 | 858 | +35 | 1,226 | 1,816 | 997 |
| html/syntax | 279 | 198 | 200 | +2 | 260 | 232 | 43 |
| css/css-conditional | 226 | 75 | 79 | +4 | 110 | 194 | 121 |
| css/selectors | 405 | 340 | 342 | +2 | 320 | 371 | 41 |
| css/css-grid | 744 | 404 | 404 | +0 | 329 | 649 | 251 |
| css/css-contain | 112 | 31 | 31 | +0 | 47 | 96 | 67 |
| css/css-typed-om | 340 | 176 | 177 | +1 | 245 | 211 | 67 |
| css/css-sizing | 260 | 114 | 114 | +0 | 133 | 198 | 95 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 264 | 264 | +0 | 277 | 309 | 56 |
| css/filter-effects | 41 | 17 | 18 | +1 | 17 | 38 | 20 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 51 | 51 | +0 | 57 | 102 | 52 |
| css/css-fonts | 173 | 101 | 101 | +0 | 88 | 140 | 46 |
| html/browsers | 804 | 123 | 127 | +4 | 498 | 629 | 503 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |
| html/webappapis | 364 | 188 | 186 | -2 | 281 | 340 | 157 |

### Visual references

| Directory | Files | 0.3.0-dev.13 | 0.3.0-dev.17 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 161 | 161 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 139 | 142 | +3 | 211 | 294 | 162 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 150 | 150 | +0 | 136 | 167 | 18 |
| css/selectors | 344 | 257 | 259 | +2 | 270 | 321 | 82 |
| css/css-grid | 1,719 | 679 | 679 | +0 | 760 | 958 | 304 |
| css/css-contain | 441 | 289 | 291 | +2 | 292 | 423 | 142 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 248 | 245 | -3 | 424 | 507 | 274 |
| css/CSS2 | 6,258 | 5,161 | 5,190 | +29 | 5,867 | 6,133 | 984 |
| css/css-text | 1,651 | 941 | 980 | +39 | 1,055 | 1,349 | 400 |
| css/filter-effects | 401 | 216 | 216 | +0 | 254 | 360 | 157 |
| css/css-writing-modes | 1,174 | 503 | 443 | -60 | 652 | 1,124 | 690 |
| css/css-backgrounds | 597 | 419 | 420 | +1 | 406 | 485 | 156 |
| css/css-transforms | 796 | 532 | 532 | +0 | 655 | 790 | 260 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 86 | 86 | +0 | 139 | 926 | 842 |
| css/css-multicol | 469 | 112 | 112 | +0 | 227 | 459 | 349 |
| css/css-view-transitions | 317 | 6 | 6 | +0 | 16 | 298 | 293 |

## Data

SHA-256 of the native Rust executable is `3568ccf8738e2c526955bbfea9aac9f39214afbb90435eb22cdbd946b9945f77`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.13/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
