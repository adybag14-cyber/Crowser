# Independent engine WPT results

Tested [Crowser 0.3.0-dev.8](https://github.com/adybag14-cyber/Crowser/commit/2b394c1489846bfe80eb74b8c4ed6f461bf531d1) on Linux x64 against Crowser 0.3.0-dev.7, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.7 | 0.3.0-dev.8 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 11,610 (53.5%) | 11,774 (54.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 13,534 (49.4%) | 14,224 (52.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,675 (99.6%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,189 | 4,298 | -3,109 | 3,110 |
| Visual references | 1,571 | 5,115 | -3,544 | 3,545 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 189 | 25 | +164 | 11,270 | 7,440 | 3,766 | 504 |
| Visual references | 981 | 291 | +690 | 13,709 | 9,834 | 4,862 | 515 |
| Crash checks | 3 | 0 | +3 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,266 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,407,285 passing subtests of 1,546,574 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 485 entirely white passes. Removing those leaves 13,739 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 2b394c1 run uses 12 functional, eight visual and two crash workers. Both complete comparisons use the same per-file deadlines. Background work and differences in scheduling can affect timeouts.
- This version includes canvas groups, WebSocket byte accounting, XML namespace serialization, editing, script scheduling, inline spacing and orthogonal layout. Further changes on main are outside the measurement.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.7 | 0.3.0-dev.8 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 270 | 270 | +0 | 287 | 250 | 20 |
| fetch | 777 | 403 | 408 | +5 | 610 | 619 | 265 |
| xhr | 444 | 315 | 322 | +7 | 357 | 412 | 97 |
| websockets | 712 | 461 | 531 | +70 | 536 | 665 | 156 |
| selection | 104 | 30 | 51 | +21 | 83 | 99 | 49 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 406 | 407 | +1 | 556 | 592 | 199 |
| html/canvas | 3,287 | 2,869 | 2,911 | +42 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 710 | 727 | +17 | 1,226 | 1,816 | 1,113 |
| html/syntax | 279 | 196 | 196 | +0 | 260 | 232 | 46 |
| css/css-conditional | 226 | 70 | 71 | +1 | 110 | 194 | 128 |
| css/selectors | 405 | 292 | 292 | +0 | 320 | 371 | 89 |
| css/css-grid | 744 | 411 | 399 | -12 | 329 | 649 | 256 |
| css/css-contain | 112 | 22 | 22 | +0 | 47 | 96 | 76 |
| css/css-typed-om | 340 | 161 | 161 | +0 | 245 | 211 | 77 |
| css/css-sizing | 260 | 93 | 92 | -1 | 133 | 198 | 117 |
| css/CSS2 | 75 | 41 | 41 | +0 | 68 | 72 | 32 |
| css/css-text | 370 | 257 | 257 | +0 | 277 | 309 | 63 |
| css/filter-effects | 41 | 10 | 10 | +0 | 17 | 38 | 28 |
| css/css-writing-modes | 86 | 54 | 52 | -2 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 38 | 38 | +0 | 42 | 44 | 15 |
| css/css-transforms | 107 | 38 | 38 | +0 | 57 | 102 | 65 |
| css/css-fonts | 173 | 89 | 89 | +0 | 88 | 140 | 58 |
| html/browsers | 804 | 102 | 102 | +0 | 498 | 629 | 528 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |

### Visual references

| Directory | Files | 0.3.0-dev.7 | 0.3.0-dev.8 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 126 | 160 | +34 | 219 | 195 | 79 |
| html/semantics | 319 | 135 | 135 | +0 | 211 | 294 | 169 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 144 | 148 | +4 | 136 | 167 | 20 |
| css/selectors | 344 | 225 | 214 | -11 | 270 | 321 | 109 |
| css/css-grid | 1,719 | 619 | 667 | +48 | 760 | 958 | 316 |
| css/css-contain | 441 | 185 | 196 | +11 | 292 | 423 | 236 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 237 | 234 | -3 | 424 | 507 | 285 |
| css/CSS2 | 6,258 | 4,484 | 4,871 | +387 | 5,867 | 6,133 | 1,290 |
| css/css-text | 1,651 | 748 | 919 | +171 | 1,055 | 1,349 | 459 |
| css/filter-effects | 401 | 177 | 206 | +29 | 254 | 360 | 165 |
| css/css-writing-modes | 1,174 | 388 | 455 | +67 | 652 | 1,124 | 678 |
| css/css-backgrounds | 597 | 227 | 225 | -2 | 406 | 485 | 298 |
| css/css-transforms | 796 | 430 | 462 | +32 | 655 | 790 | 329 |
| css/css-fonts | 376 | 151 | 155 | +4 | 221 | 311 | 178 |
| css/css-break | 1,098 | 72 | 78 | +6 | 139 | 926 | 850 |
| css/css-multicol | 469 | 107 | 110 | +3 | 227 | 459 | 351 |
| css/css-masking | 536 | 227 | 207 | -20 | 331 | 514 | 313 |

## Data

SHA-256 of the native Rust executable is `81999d5bebcb5b2679fe0bde1b796bade126896cf3787bf18a789e0c48b54ea6`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.7/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
