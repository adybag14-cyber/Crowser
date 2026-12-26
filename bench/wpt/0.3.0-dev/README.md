# Independent engine WPT results

Tested [Crowser 0.3.0-dev](https://github.com/adybag14-cyber/Crowser/commit/d2237896a93223a2a0228c72c1d61ed55ebf7ea4) on Linux x64 against Crowser 0.2.2, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.2.2 | 0.3.0-dev | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 8,005 (36.9%) | 10,144 (46.8%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 9,984 (36.5%) | 11,953 (43.7%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,676 (99.6%) | 1,676 (99.6%) | 1,682 (100.0%) | 1,641 (97.6%) |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 2,189 | 50 | +2,139 | 9,782 | 8,928 | 5,093 | 362 |
| Visual references | 2,795 | 826 | +1,969 | 11,489 | 12,054 | 6,932 | 464 |
| Crash checks | 0 | 0 | +0 | 1,635 | 6 | 6 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 9,778 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,379,660 passing subtests of 1,542,539 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 638 entirely white passes. Removing those leaves 11,315 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.2.2 | 0.3.0-dev | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 440 | 1,283 | +843 | 1,030 | 1,319 | 42 |
| workers | 345 | 129 | 196 | +67 | 278 | 306 | 121 |
| streams | 297 | 39 | 74 | +35 | 287 | 250 | 178 |
| fetch | 777 | 199 | 312 | +113 | 610 | 619 | 347 |
| eventsource | 111 | 0 | 0 | +0 | 108 | 105 | 105 |
| dom | 653 | 341 | 371 | +30 | 556 | 592 | 233 |
| html/canvas | 3,287 | 1,951 | 2,557 | +606 | 3,058 | 3,044 | 528 |
| html/semantics | 2,099 | 534 | 583 | +49 | 1,226 | 1,816 | 1,255 |
| html/syntax | 279 | 44 | 43 | -1 | 260 | 232 | 193 |
| css/css-conditional | 226 | 8 | 8 | +0 | 110 | 194 | 186 |
| css/selectors | 405 | 149 | 303 | +154 | 320 | 371 | 80 |
| css/css-grid | 744 | 196 | 282 | +86 | 329 | 649 | 372 |
| css/CSS2 | 75 | 40 | 40 | +0 | 68 | 72 | 33 |
| css/css-writing-modes | 86 | 40 | 33 | -7 | 61 | 82 | 50 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 31 | 36 | +5 | 57 | 102 | 67 |
| css/css-fonts | 173 | 79 | 81 | +2 | 88 | 140 | 65 |
| html/browsers | 804 | 92 | 98 | +6 | 498 | 629 | 532 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |
| websockets | 712 | 453 | 461 | +8 | 536 | 665 | 221 |

### Visual references

| Directory | Files | 0.2.2 | 0.3.0-dev | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 7 | 5 | -2 | 6 | 7 | 2 |
| dom | 5 | 0 | 0 | +0 | 5 | 4 | 4 |
| html/canvas | 305 | 106 | 114 | +8 | 219 | 195 | 84 |
| html/semantics | 319 | 139 | 137 | -2 | 211 | 294 | 167 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 114 | 123 | +9 | 136 | 167 | 45 |
| css/selectors | 344 | 218 | 251 | +33 | 270 | 321 | 72 |
| css/css-grid | 1,719 | 406 | 603 | +197 | 760 | 958 | 382 |
| css/CSS2 | 6,258 | 2,249 | 3,557 | +1,308 | 5,867 | 6,133 | 2,599 |
| css/css-writing-modes | 1,174 | 121 | 145 | +24 | 652 | 1,124 | 984 |
| css/css-backgrounds | 597 | 149 | 186 | +37 | 406 | 485 | 323 |
| css/css-transforms | 796 | 401 | 393 | -8 | 655 | 790 | 397 |
| css/css-fonts | 376 | 152 | 151 | -1 | 221 | 311 | 180 |
| css/css-break | 1,098 | 30 | 69 | +39 | 139 | 926 | 859 |
| css/css-text | 1,651 | 738 | 739 | +1 | 1,055 | 1,349 | 648 |
| css/css-multicol | 469 | 83 | 105 | +22 | 227 | 459 | 356 |
| css/css-masking | 536 | 226 | 191 | -35 | 331 | 514 | 330 |

## Data

SHA-256 of the native Rust executable is `6a6c21638479bd1e7f2516af1f3a25fae5581e0f2e751849d45c9f0fd5cd9ca0`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Prior Rust release](../0.2.2/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
