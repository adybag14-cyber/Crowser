# Independent engine WPT results

Tested [Crowser 0.3.0-dev.5](https://github.com/adybag14-cyber/Crowser/commit/ef8747c82e46d845f5b73dc4ae2469cd667ed449) on Linux x64 against Crowser 0.2.2, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.2.2 | 0.3.0-dev.5 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 8,005 (36.9%) | 11,052 (51.0%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 9,984 (36.5%) | 12,985 (47.4%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,676 (99.6%) | 1,676 (99.6%) | 1,682 (100.0%) | 1,641 (97.6%) |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 3,160 | 113 | +3,047 | 10,653 | 8,057 | 4,275 | 399 |
| Visual references | 3,915 | 914 | +3,001 | 12,463 | 11,080 | 5,991 | 522 |
| Crash checks | 1 | 1 | +0 | 1,635 | 6 | 6 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 10,649 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,398,390 passing subtests of 1,544,743 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 592 entirely white passes. Removing those leaves 12,393 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- This later run used 12 functional workers, eight visual workers and two crash workers. The three earlier development runs used eight, five and two. The per-file deadlines stayed fixed. Higher concurrency can change scheduling and timeouts.
- The primary change since aa66453 is live event streaming plus controller work. A further same-address history and modal dialog change on main was tested separately. All 144 selected history files retained their pass/fail status in that focused check.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.2.2 | 0.3.0-dev.5 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 440 | 1,283 | +843 | 1,030 | 1,319 | 42 |
| workers | 345 | 129 | 197 | +68 | 278 | 306 | 120 |
| streams | 297 | 39 | 74 | +35 | 287 | 250 | 178 |
| fetch | 777 | 199 | 316 | +117 | 610 | 619 | 343 |
| eventsource | 111 | 0 | 106 | +106 | 108 | 105 | 5 |
| dom | 653 | 341 | 405 | +64 | 556 | 592 | 201 |
| html/canvas | 3,287 | 1,951 | 2,869 | +918 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 534 | 711 | +177 | 1,226 | 1,816 | 1,129 |
| html/syntax | 279 | 44 | 196 | +152 | 260 | 232 | 46 |
| css/css-conditional | 226 | 8 | 65 | +57 | 110 | 194 | 134 |
| css/selectors | 405 | 149 | 292 | +143 | 320 | 371 | 89 |
| css/css-grid | 744 | 196 | 284 | +88 | 329 | 649 | 371 |
| css/CSS2 | 75 | 40 | 40 | +0 | 68 | 72 | 33 |
| css/css-writing-modes | 86 | 40 | 33 | -7 | 61 | 82 | 50 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 31 | 38 | +7 | 57 | 102 | 65 |
| css/css-fonts | 173 | 79 | 89 | +10 | 88 | 140 | 58 |
| html/browsers | 804 | 92 | 100 | +8 | 498 | 629 | 530 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |
| websockets | 712 | 453 | 461 | +8 | 536 | 665 | 221 |

### Visual references

| Directory | Files | 0.2.2 | 0.3.0-dev.5 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 7 | 5 | -2 | 6 | 7 | 2 |
| dom | 5 | 0 | 2 | +2 | 5 | 4 | 2 |
| html/canvas | 305 | 106 | 126 | +20 | 219 | 195 | 78 |
| html/semantics | 319 | 139 | 135 | -4 | 211 | 294 | 169 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 114 | 144 | +30 | 136 | 167 | 24 |
| css/selectors | 344 | 218 | 225 | +7 | 270 | 321 | 98 |
| css/css-grid | 1,719 | 406 | 603 | +197 | 760 | 958 | 381 |
| css/CSS2 | 6,258 | 2,249 | 4,300 | +2,051 | 5,867 | 6,133 | 1,866 |
| css/css-writing-modes | 1,174 | 121 | 146 | +25 | 652 | 1,124 | 983 |
| css/css-backgrounds | 597 | 149 | 221 | +72 | 406 | 485 | 302 |
| css/css-transforms | 796 | 401 | 402 | +1 | 655 | 790 | 389 |
| css/css-fonts | 376 | 152 | 151 | -1 | 221 | 311 | 180 |
| css/css-break | 1,098 | 30 | 71 | +41 | 139 | 926 | 857 |
| css/css-text | 1,651 | 738 | 749 | +11 | 1,055 | 1,349 | 634 |
| css/css-multicol | 469 | 83 | 106 | +23 | 227 | 459 | 355 |
| css/css-masking | 536 | 226 | 212 | -14 | 331 | 514 | 308 |

## Data

SHA-256 of the native Rust executable is `396dd2b920a4ba6962f6e730adf308ff7729d4189ffda71d7e743a463dd2663e`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Prior Rust release](../0.2.2/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
