# Independent engine WPT results

Tested [Crowser 0.3.0-dev.90](https://github.com/adybag14-cyber/Crowser/commit/bf03ed4ca5a38320800690fa96918a6d863a79cd) on Linux x64 against Crowser 0.3.0-dev.85, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.85 | 0.3.0-dev.90 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,035 (69.3%) | 15,084 (69.6%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 17,088 (62.4%) | 17,520 (64.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,680 (99.9%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 201 functional files.**

The combined goal requires a strict lead on both functional and visual totals. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,515 | 2,314 | +201 | 0 |
| Visual references | 3,032 | 3,280 | -248 | 249 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 56 | 7 | +49 | 14,250 | 4,460 | 1,951 | 834 |
| Visual references | 498 | 66 | +432 | 16,708 | 6,835 | 3,069 | 812 |
| Crash checks | 0 | 0 | +0 | 1,639 | 2 | 2 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,248 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,538,742 passing subtests of 1,607,791 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 493 entirely white passes. Removing those leaves 17,027 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The bf03ed4 run used the same pinned files, controls, deadlines and worker counts as dev.85. Concurrent activity can affect timing.
- Changes include anonymous blocks, bidi ordering, principal writing modes, replaced element sizing, embedded surfaces and motion paths.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.90 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 242 | +0 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 490 | 490 | +0 | 610 | 619 | 202 |
| xhr | 444 | 352 | 351 | -1 | 357 | 412 | 73 |
| websockets | 712 | 679 | 678 | -1 | 536 | 665 | 17 |
| selection | 104 | 72 | 72 | +0 | 83 | 99 | 28 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 476 | 476 | +0 | 556 | 592 | 130 |
| html/canvas | 3,287 | 3,010 | 3,010 | +0 | 3,058 | 3,044 | 134 |
| html/semantics | 2,099 | 1,385 | 1,394 | +9 | 1,226 | 1,816 | 512 |
| html/syntax | 279 | 205 | 205 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 149 | 151 | +2 | 110 | 194 | 52 |
| css/selectors | 405 | 344 | 344 | +0 | 320 | 371 | 39 |
| css/css-grid | 744 | 443 | 444 | +1 | 329 | 649 | 211 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 248 | 249 | +1 | 245 | 211 | 16 |
| css/css-sizing | 260 | 121 | 126 | +5 | 133 | 198 | 83 |
| css/CSS2 | 75 | 50 | 55 | +5 | 68 | 72 | 18 |
| css/css-text | 370 | 277 | 277 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 58 | 63 | +5 | 61 | 82 | 20 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 81 | 81 | +0 | 57 | 102 | 22 |
| css/css-fonts | 173 | 118 | 118 | +0 | 88 | 140 | 34 |
| html/browsers | 804 | 359 | 363 | +4 | 498 | 629 | 315 |
| css/css-anchor-position | 270 | 78 | 79 | +1 | 35 | 251 | 176 |
| html/webappapis | 364 | 214 | 214 | +0 | 281 | 340 | 130 |

### Visual references

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.90 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 24 | 24 | +0 | 15 | 23 | 0 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 164 | 164 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 180 | 183 | +3 | 211 | 294 | 122 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 265 | 265 | +0 | 270 | 321 | 76 |
| css/css-grid | 1,719 | 691 | 701 | +10 | 760 | 958 | 279 |
| css/css-contain | 441 | 313 | 314 | +1 | 292 | 423 | 123 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 322 | 349 | +27 | 424 | 507 | 173 |
| css/CSS2 | 6,258 | 5,338 | 5,433 | +95 | 5,867 | 6,133 | 742 |
| css/css-text | 1,651 | 986 | 993 | +7 | 1,055 | 1,349 | 389 |
| css/filter-effects | 401 | 217 | 218 | +1 | 254 | 360 | 155 |
| css/css-writing-modes | 1,174 | 511 | 649 | +138 | 652 | 1,124 | 485 |
| css/css-backgrounds | 597 | 424 | 424 | +0 | 406 | 485 | 153 |
| css/css-transforms | 796 | 578 | 579 | +1 | 655 | 790 | 213 |
| css/css-fonts | 376 | 168 | 167 | -1 | 221 | 311 | 167 |
| css/css-break | 1,098 | 373 | 377 | +4 | 139 | 926 | 564 |
| css/css-view-transitions | 317 | 72 | 66 | -6 | 16 | 298 | 238 |
| css/css-flexbox | 1,021 | 787 | 798 | +11 | 866 | 1,000 | 202 |

## Data

SHA-256 of the native Rust executable is `6e82594719598d114f1a509c7c3f73ab01fab12ea4b8493ace6aec14c731dce2`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.85/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
