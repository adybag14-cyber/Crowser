# Independent engine WPT results

Tested [Crowser 0.3.0-dev.60](https://github.com/adybag14-cyber/Crowser/commit/48c6d55075bd425e79eb4c63f5b5fce017d380ce) on Linux x64 against Crowser 0.3.0-dev.56, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.56 | 0.3.0-dev.60 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 14,056 (64.8%) | 14,147 (65.2%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 16,973 (62.0%) | 17,039 (62.2%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,679 (99.8%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,037 | 2,773 | -736 | 737 |
| Visual references | 2,733 | 3,462 | -729 | 730 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 96 | 5 | +91 | 13,410 | 5,300 | 2,379 | 737 |
| Visual references | 66 | 0 | +66 | 16,229 | 7,314 | 3,253 | 810 |
| Crash checks | 1 | 0 | +1 | 1,639 | 2 | 2 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 13,405 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,520,969 passing subtests of 1,597,743 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 503 entirely white passes. Removing those leaves 16,536 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 48c6d55 run used 12 functional, eight visual and three crash workers, with the same inventory, controls and deadlines as dev.56. Other builds and tests can affect timing.
- This checkpoint includes joint session history, XHR, byte ranges, scoped view transitions and allocation and sandbox changes. Later parser and canvas changes are outside this comparison.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.56 | 0.3.0-dev.60 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 213 | 213 | +0 | 278 | 306 | 104 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 480 | 483 | +3 | 610 | 619 | 208 |
| xhr | 444 | 329 | 351 | +22 | 357 | 412 | 73 |
| websockets | 712 | 670 | 670 | +0 | 536 | 665 | 21 |
| selection | 104 | 72 | 72 | +0 | 83 | 99 | 28 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 460 | 461 | +1 | 556 | 592 | 146 |
| html/canvas | 3,287 | 3,006 | 3,006 | +0 | 3,058 | 3,044 | 138 |
| html/semantics | 2,099 | 1,121 | 1,119 | -2 | 1,226 | 1,816 | 768 |
| html/syntax | 279 | 200 | 200 | +0 | 260 | 232 | 43 |
| css/css-conditional | 226 | 114 | 114 | +0 | 110 | 194 | 87 |
| css/selectors | 405 | 344 | 344 | +0 | 320 | 371 | 39 |
| css/css-grid | 744 | 432 | 432 | +0 | 329 | 649 | 223 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 214 | 214 | +0 | 245 | 211 | 49 |
| css/css-sizing | 260 | 120 | 120 | +0 | 133 | 198 | 89 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 265 | 265 | +0 | 277 | 309 | 55 |
| css/filter-effects | 41 | 18 | 18 | +0 | 17 | 38 | 20 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 82 | 82 | +0 | 57 | 102 | 21 |
| css/css-fonts | 173 | 101 | 101 | +0 | 88 | 140 | 46 |
| html/browsers | 804 | 293 | 330 | +37 | 498 | 629 | 344 |
| css/css-anchor-position | 270 | 76 | 76 | +0 | 35 | 251 | 179 |
| html/webappapis | 364 | 199 | 199 | +0 | 281 | 340 | 144 |

### Visual references

| Directory | Files | 0.3.0-dev.56 | 0.3.0-dev.60 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 24 | 24 | +0 | 15 | 23 | 0 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 161 | 161 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 171 | 171 | +0 | 211 | 294 | 133 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 152 | 152 | +0 | 136 | 167 | 17 |
| css/selectors | 344 | 265 | 265 | +0 | 270 | 321 | 76 |
| css/css-grid | 1,719 | 685 | 685 | +0 | 760 | 958 | 295 |
| css/css-contain | 441 | 312 | 312 | +0 | 292 | 423 | 125 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 322 | 322 | +0 | 424 | 507 | 200 |
| css/CSS2 | 6,258 | 5,338 | 5,338 | +0 | 5,867 | 6,133 | 836 |
| css/css-text | 1,651 | 981 | 981 | +0 | 1,055 | 1,349 | 399 |
| css/filter-effects | 401 | 217 | 217 | +0 | 254 | 360 | 156 |
| css/css-writing-modes | 1,174 | 511 | 511 | +0 | 652 | 1,124 | 622 |
| css/css-backgrounds | 597 | 422 | 422 | +0 | 406 | 485 | 154 |
| css/css-transforms | 796 | 578 | 578 | +0 | 655 | 790 | 214 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 373 | 373 | +0 | 139 | 926 | 568 |
| css/css-view-transitions | 317 | 6 | 72 | +66 | 16 | 298 | 233 |
| css/css-flexbox | 1,021 | 790 | 790 | +0 | 866 | 1,000 | 210 |

## Data

SHA-256 of the native Rust executable is `ff39cbc532139c3944c2fdaa650fe304bea808fbe35cc49471a40300484f52e3`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.56/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
