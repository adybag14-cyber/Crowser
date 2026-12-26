# Independent engine WPT results

Tested [Crowser 0.3.0-dev.13](https://github.com/adybag14-cyber/Crowser/commit/249d7d13734566ee1903757f4387c16452e15bcd) on Linux x64 against Crowser 0.3.0-dev.12, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.12 | 0.3.0-dev.13 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 12,265 (56.6%) | 12,429 (57.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 14,887 (54.4%) | 15,277 (55.8%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,387 | 3,841 | -2,454 | 2,455 |
| Visual references | 1,674 | 4,165 | -2,491 | 2,492 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 181 | 17 | +164 | 11,885 | 6,825 | 3,334 | 544 |
| Visual references | 440 | 50 | +390 | 14,715 | 8,828 | 3,939 | 562 |
| Crash checks | 0 | 0 | +0 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,881 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,444,678 passing subtests of 1,541,793 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 500 entirely white passes. Removing those leaves 14,777 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 249d7d1 run uses 12 functional, eight visual and two crash workers under the same limits as 2b105b1. Concurrent builds and scheduling can affect timeouts.
- This checkpoint covers float wrapping, scrollports, sticky positioning, compositing, responsive images, Origins and canvas dimensions. Subsequent XML changes are outside this comparison.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.12 | 0.3.0-dev.13 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 270 | 270 | +0 | 287 | 250 | 20 |
| fetch | 777 | 467 | 467 | +0 | 610 | 619 | 220 |
| xhr | 444 | 324 | 322 | -2 | 357 | 412 | 97 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 71 | +0 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 417 | 417 | +0 | 556 | 592 | 189 |
| html/canvas | 3,287 | 2,911 | 2,923 | +12 | 3,058 | 3,044 | 210 |
| html/semantics | 2,099 | 803 | 823 | +20 | 1,226 | 1,816 | 1,028 |
| html/syntax | 279 | 198 | 198 | +0 | 260 | 232 | 44 |
| css/css-conditional | 226 | 75 | 75 | +0 | 110 | 194 | 124 |
| css/selectors | 405 | 340 | 340 | +0 | 320 | 371 | 42 |
| css/css-grid | 744 | 401 | 404 | +3 | 329 | 649 | 251 |
| css/css-contain | 112 | 30 | 31 | +1 | 47 | 96 | 67 |
| css/css-typed-om | 340 | 175 | 176 | +1 | 245 | 211 | 68 |
| css/css-sizing | 260 | 114 | 114 | +0 | 133 | 198 | 95 |
| css/CSS2 | 75 | 48 | 50 | +2 | 68 | 72 | 23 |
| css/css-text | 370 | 264 | 264 | +0 | 277 | 309 | 56 |
| css/filter-effects | 41 | 17 | 17 | +0 | 17 | 38 | 21 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 51 | 51 | +0 | 57 | 102 | 52 |
| css/css-fonts | 173 | 101 | 101 | +0 | 88 | 140 | 46 |
| html/browsers | 804 | 107 | 123 | +16 | 498 | 629 | 507 |
| css/css-anchor-position | 270 | 22 | 21 | -1 | 35 | 251 | 231 |

### Visual references

| Directory | Files | 0.3.0-dev.12 | 0.3.0-dev.13 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 160 | 161 | +1 | 219 | 195 | 78 |
| html/semantics | 319 | 137 | 139 | +2 | 211 | 294 | 165 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 150 | 150 | +0 | 136 | 167 | 18 |
| css/selectors | 344 | 257 | 257 | +0 | 270 | 321 | 84 |
| css/css-grid | 1,719 | 672 | 679 | +7 | 760 | 958 | 304 |
| css/css-contain | 441 | 297 | 289 | -8 | 292 | 423 | 144 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 247 | 248 | +1 | 424 | 507 | 271 |
| css/CSS2 | 6,258 | 5,029 | 5,161 | +132 | 5,867 | 6,133 | 1,013 |
| css/css-text | 1,651 | 941 | 941 | +0 | 1,055 | 1,349 | 438 |
| css/filter-effects | 401 | 211 | 216 | +5 | 254 | 360 | 157 |
| css/css-writing-modes | 1,174 | 464 | 503 | +39 | 652 | 1,124 | 630 |
| css/css-backgrounds | 597 | 410 | 419 | +9 | 406 | 485 | 157 |
| css/css-transforms | 796 | 526 | 532 | +6 | 655 | 790 | 260 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 80 | 86 | +6 | 139 | 926 | 842 |
| css/css-multicol | 469 | 113 | 112 | -1 | 227 | 459 | 349 |
| css/css-view-transitions | 317 | 6 | 6 | +0 | 16 | 298 | 293 |
| css/css-gaps | 562 | 32 | 32 | +0 | 31 | 304 | 272 |

## Data

SHA-256 of the native Rust executable is `3fc4027c288cd68b4cec6ec59821bd854d99a4fd785e45a688ba39d7a70f8504`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.12/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
