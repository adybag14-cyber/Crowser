# Independent engine WPT results

Tested [Crowser 0.3.0-dev.26](https://github.com/adybag14-cyber/Crowser/commit/b4357e7a2e72eab489812d8cf059ac856b00e359) on Linux x64 against Crowser 0.3.0-dev.23, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.23 | 0.3.0-dev.26 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 12,792 (59.0%) | 12,958 (59.8%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 16,094 (58.8%) | 16,544 (60.4%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,679 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,616 | 3,541 | -1,925 | 1,926 |
| Visual references | 2,484 | 3,708 | -1,224 | 1,225 |
| Crash checks | 0 | 3 | -3 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 179 | 13 | +166 | 12,360 | 6,350 | 3,043 | 598 |
| Visual references | 504 | 54 | +450 | 15,768 | 7,775 | 3,489 | 776 |
| Crash checks | 1 | 0 | +1 | 1,638 | 3 | 3 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 12,355 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,494,814 passing subtests of 1,592,191 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 500 entirely white passes. Removing those leaves 16,044 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The b4357e7 comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.
- This run includes multicolumn layout, repeated JS string additions, WebVTT text tracks, and an intermediate redirect permission check. The portable preview binaries have separate CPU flags and validation.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.23 | 0.3.0-dev.26 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 213 | 213 | +0 | 278 | 306 | 104 |
| streams | 297 | 277 | 277 | +0 | 287 | 250 | 13 |
| fetch | 777 | 474 | 479 | +5 | 610 | 619 | 209 |
| xhr | 444 | 322 | 325 | +3 | 357 | 412 | 94 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 71 | +0 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 447 | 448 | +1 | 556 | 592 | 158 |
| html/canvas | 3,287 | 2,923 | 2,923 | +0 | 3,058 | 3,044 | 210 |
| html/semantics | 2,099 | 882 | 1,006 | +124 | 1,226 | 1,816 | 874 |
| html/syntax | 279 | 200 | 200 | +0 | 260 | 232 | 43 |
| css/css-conditional | 226 | 79 | 79 | +0 | 110 | 194 | 120 |
| css/selectors | 405 | 342 | 342 | +0 | 320 | 371 | 41 |
| css/css-grid | 744 | 404 | 404 | +0 | 329 | 649 | 251 |
| css/css-contain | 112 | 31 | 31 | +0 | 47 | 96 | 67 |
| css/css-typed-om | 340 | 177 | 177 | +0 | 245 | 211 | 67 |
| css/css-sizing | 260 | 114 | 114 | +0 | 133 | 198 | 95 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 264 | 264 | +0 | 277 | 309 | 56 |
| css/filter-effects | 41 | 18 | 18 | +0 | 17 | 38 | 20 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 51 | 51 | +0 | 57 | 102 | 52 |
| css/css-fonts | 173 | 101 | 101 | +0 | 88 | 140 | 46 |
| webmessaging | 170 | 119 | 119 | +0 | 144 | 159 | 47 |
| css/css-tables | 124 | 65 | 65 | +0 | 89 | 114 | 53 |
| css/css-counter-styles | 16 | 11 | 11 | +0 | 0 | 11 | 3 |
| css/css-align | 265 | 182 | 177 | -5 | 111 | 201 | 40 |
| css/css-multicol | 96 | 31 | 55 | +24 | 49 | 89 | 35 |
| css/css-break | 47 | 13 | 25 | +12 | 22 | 40 | 15 |
| html/browsers | 804 | 127 | 127 | +0 | 498 | 629 | 503 |
| css/css-anchor-position | 270 | 21 | 21 | +0 | 35 | 251 | 231 |

### Visual references

| Directory | Files | 0.3.0-dev.23 | 0.3.0-dev.26 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 161 | 161 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 142 | 142 | +0 | 211 | 294 | 162 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 150 | 151 | +1 | 136 | 167 | 17 |
| css/selectors | 344 | 259 | 259 | +0 | 270 | 321 | 82 |
| css/css-grid | 1,719 | 678 | 678 | +0 | 760 | 958 | 304 |
| css/css-contain | 441 | 291 | 290 | -1 | 292 | 423 | 143 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 245 | 249 | +4 | 424 | 507 | 270 |
| css/CSS2 | 6,258 | 5,321 | 5,319 | -2 | 5,867 | 6,133 | 855 |
| css/css-text | 1,651 | 980 | 981 | +1 | 1,055 | 1,349 | 399 |
| css/filter-effects | 401 | 216 | 216 | +0 | 254 | 360 | 157 |
| css/css-writing-modes | 1,174 | 511 | 511 | +0 | 652 | 1,124 | 622 |
| css/css-backgrounds | 597 | 421 | 421 | +0 | 406 | 485 | 155 |
| css/css-transforms | 796 | 532 | 532 | +0 | 655 | 790 | 260 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-tables | 158 | 117 | 117 | +0 | 137 | 143 | 33 |
| css/css-counter-styles | 423 | 386 | 386 | +0 | 47 | 259 | 24 |
| css/css-align | 93 | 35 | 35 | +0 | 47 | 80 | 46 |
| css/css-multicol | 469 | 112 | 265 | +153 | 227 | 459 | 195 |
| css/css-break | 1,098 | 86 | 372 | +286 | 139 | 926 | 569 |
| css/css-view-transitions | 317 | 6 | 6 | +0 | 16 | 298 | 293 |
| css/css-gaps | 562 | 32 | 39 | +7 | 31 | 304 | 265 |

## Data

SHA-256 of the native Rust executable is `6c4dc23ba7b1772277d0d4adeae5ee7d6c97d0fb051cd6a2ef6bc2d225bffdaf`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.23/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
