# Independent engine WPT results

Tested [Crowser 0.3.0-dev.9](https://github.com/adybag14-cyber/Crowser/commit/88013a96fd827efac8933c14d433e44c9b3a7a0d) on Linux x64 against Crowser 0.3.0-dev.8, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.8 | 0.3.0-dev.9 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 11,774 (54.3%) | 11,884 (54.8%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 14,224 (52.0%) | 14,397 (52.6%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,207 | 4,206 | -2,999 | 3,000 |
| Visual references | 1,619 | 4,990 | -3,371 | 3,372 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 124 | 14 | +110 | 11,363 | 7,347 | 3,682 | 521 |
| Visual references | 181 | 8 | +173 | 13,881 | 9,662 | 4,737 | 516 |
| Crash checks | 0 | 0 | +0 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,359 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,408,925 passing subtests of 1,546,461 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 489 entirely white passes. Removing those leaves 13,908 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 88013a9 run uses 12 functional, eight visual and two crash workers. The same control IDs and deadlines apply. Scheduling can affect timeouts.
- This checkpoint includes containment, visibility, typed module imports, form ranges, navigation between cells, frame lookups and SVG pattern rendering. The subsequent cache and masking work is outside this comparison.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.8 | 0.3.0-dev.9 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 270 | 270 | +0 | 287 | 250 | 20 |
| fetch | 777 | 408 | 410 | +2 | 610 | 619 | 264 |
| xhr | 444 | 322 | 323 | +1 | 357 | 412 | 96 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 51 | 71 | +20 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 407 | 411 | +4 | 556 | 592 | 195 |
| html/canvas | 3,287 | 2,911 | 2,911 | +0 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 727 | 773 | +46 | 1,226 | 1,816 | 1,077 |
| html/syntax | 279 | 196 | 196 | +0 | 260 | 232 | 46 |
| css/css-conditional | 226 | 71 | 72 | +1 | 110 | 194 | 127 |
| css/selectors | 405 | 292 | 292 | +0 | 320 | 371 | 89 |
| css/css-grid | 744 | 399 | 399 | +0 | 329 | 649 | 256 |
| css/css-contain | 112 | 22 | 29 | +7 | 47 | 96 | 69 |
| css/css-typed-om | 340 | 161 | 174 | +13 | 245 | 211 | 69 |
| css/css-sizing | 260 | 92 | 94 | +2 | 133 | 198 | 115 |
| css/CSS2 | 75 | 41 | 41 | +0 | 68 | 72 | 32 |
| css/css-text | 370 | 257 | 257 | +0 | 277 | 309 | 63 |
| css/filter-effects | 41 | 10 | 10 | +0 | 17 | 38 | 28 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 38 | 38 | +0 | 57 | 102 | 65 |
| css/css-fonts | 173 | 89 | 89 | +0 | 88 | 140 | 58 |
| html/browsers | 804 | 102 | 107 | +5 | 498 | 629 | 523 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |

### Visual references

| Directory | Files | 0.3.0-dev.8 | 0.3.0-dev.9 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 160 | 160 | +0 | 219 | 195 | 79 |
| html/semantics | 319 | 135 | 137 | +2 | 211 | 294 | 167 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 148 | 150 | +2 | 136 | 167 | 18 |
| css/selectors | 344 | 214 | 214 | +0 | 270 | 321 | 109 |
| css/css-grid | 1,719 | 667 | 672 | +5 | 760 | 958 | 311 |
| css/css-contain | 441 | 196 | 298 | +102 | 292 | 423 | 135 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 234 | 247 | +13 | 424 | 507 | 272 |
| css/CSS2 | 6,258 | 4,871 | 4,871 | +0 | 5,867 | 6,133 | 1,290 |
| css/css-text | 1,651 | 919 | 919 | +0 | 1,055 | 1,349 | 459 |
| css/filter-effects | 401 | 206 | 208 | +2 | 254 | 360 | 163 |
| css/css-writing-modes | 1,174 | 455 | 455 | +0 | 652 | 1,124 | 678 |
| css/css-backgrounds | 597 | 225 | 225 | +0 | 406 | 485 | 298 |
| css/css-transforms | 796 | 462 | 504 | +42 | 655 | 790 | 287 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 78 | 80 | +2 | 139 | 926 | 848 |
| css/css-multicol | 469 | 110 | 113 | +3 | 227 | 459 | 348 |
| css/css-masking | 536 | 207 | 207 | +0 | 331 | 514 | 313 |

## Data

SHA-256 of the native Rust executable is `de5b569557c23e9420e54f85b96882636e0d4750226dffae18c93e284fae565b`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.8/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
