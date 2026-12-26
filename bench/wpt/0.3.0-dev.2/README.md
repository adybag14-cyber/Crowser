# Independent engine WPT results

Tested [Crowser 0.3.0-dev.2](https://github.com/adybag14-cyber/Crowser/commit/e03185343db9d70cdb89e0c68b922cca243f1562) on Linux x64 against Crowser 0.2.2, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.2.2 | 0.3.0-dev.2 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 8,005 (36.9%) | 10,892 (50.2%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 9,984 (36.5%) | 12,539 (45.8%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,676 (99.6%) | 1,676 (99.6%) | 1,682 (100.0%) | 1,641 (97.6%) |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 2,998 | 111 | +2,887 | 10,495 | 8,215 | 4,422 | 397 |
| Visual references | 3,424 | 869 | +2,555 | 12,068 | 11,475 | 6,367 | 471 |
| Crash checks | 1 | 1 | +0 | 1,635 | 6 | 6 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 10,491 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,396,442 passing subtests of 1,544,369 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 635 entirely white passes. Removing those leaves 11,904 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.2.2 | 0.3.0-dev.2 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 440 | 1,283 | +843 | 1,030 | 1,319 | 42 |
| workers | 345 | 129 | 197 | +68 | 278 | 306 | 120 |
| streams | 297 | 39 | 74 | +35 | 287 | 250 | 178 |
| fetch | 777 | 199 | 311 | +112 | 610 | 619 | 348 |
| eventsource | 111 | 0 | 90 | +90 | 108 | 105 | 21 |
| dom | 653 | 341 | 405 | +64 | 556 | 592 | 201 |
| html/canvas | 3,287 | 1,951 | 2,869 | +918 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 534 | 598 | +64 | 1,226 | 1,816 | 1,241 |
| html/syntax | 279 | 44 | 196 | +152 | 260 | 232 | 46 |
| css/css-conditional | 226 | 8 | 64 | +56 | 110 | 194 | 135 |
| css/selectors | 405 | 149 | 276 | +127 | 320 | 371 | 105 |
| css/css-grid | 744 | 196 | 284 | +88 | 329 | 649 | 371 |
| css/CSS2 | 75 | 40 | 40 | +0 | 68 | 72 | 33 |
| css/css-writing-modes | 86 | 40 | 33 | -7 | 61 | 82 | 50 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 31 | 38 | +7 | 57 | 102 | 65 |
| css/css-fonts | 173 | 79 | 89 | +10 | 88 | 140 | 59 |
| html/browsers | 804 | 92 | 100 | +8 | 498 | 629 | 530 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |
| websockets | 712 | 453 | 461 | +8 | 536 | 665 | 221 |

### Visual references

| Directory | Files | 0.2.2 | 0.3.0-dev.2 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 7 | 5 | -2 | 6 | 7 | 2 |
| dom | 5 | 0 | 2 | +2 | 5 | 4 | 2 |
| html/canvas | 305 | 106 | 126 | +20 | 219 | 195 | 78 |
| html/semantics | 319 | 139 | 138 | -1 | 211 | 294 | 166 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 114 | 125 | +11 | 136 | 167 | 43 |
| css/selectors | 344 | 218 | 252 | +34 | 270 | 321 | 71 |
| css/css-grid | 1,719 | 406 | 604 | +198 | 760 | 958 | 380 |
| css/CSS2 | 6,258 | 2,249 | 4,082 | +1,833 | 5,867 | 6,133 | 2,079 |
| css/css-writing-modes | 1,174 | 121 | 146 | +25 | 652 | 1,124 | 983 |
| css/css-backgrounds | 597 | 149 | 187 | +38 | 406 | 485 | 322 |
| css/css-transforms | 796 | 401 | 392 | -9 | 655 | 790 | 398 |
| css/css-fonts | 376 | 152 | 151 | -1 | 221 | 311 | 180 |
| css/css-break | 1,098 | 30 | 71 | +41 | 139 | 926 | 857 |
| css/css-text | 1,651 | 738 | 738 | +0 | 1,055 | 1,349 | 649 |
| css/css-multicol | 469 | 83 | 106 | +23 | 227 | 459 | 355 |
| css/css-masking | 536 | 226 | 191 | -35 | 331 | 514 | 330 |

## Data

SHA-256 of the native Rust executable is `00d575eb6bcb759d090c9725bea3fa215e67baad3f5decb8b3905e0099edce2f`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Prior Rust release](../0.2.2/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
