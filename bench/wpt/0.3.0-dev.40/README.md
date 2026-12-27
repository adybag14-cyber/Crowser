# Independent engine WPT results

Tested [Crowser 0.3.0-dev.40](https://github.com/adybag14-cyber/Crowser/commit/384899b85345a7ba5a298ebe9ddbf43698afdb41) on Linux x64 against Crowser 0.3.0-dev.33, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.33 | 0.3.0-dev.40 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 13,213 (60.9%) | 13,332 (61.5%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 16,634 (60.8%) | 16,861 (61.6%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,679 (99.8%) | 1,679 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,744 | 3,295 | -1,551 | 1,552 |
| Visual references | 2,666 | 3,573 | -907 | 908 |
| Crash checks | 0 | 3 | -3 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 139 | 20 | +119 | 12,687 | 6,023 | 2,830 | 645 |
| Visual references | 247 | 20 | +227 | 16,060 | 7,483 | 3,358 | 801 |
| Crash checks | 0 | 0 | +0 | 1,638 | 3 | 3 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 12,682 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,514,138 passing subtests of 1,594,610 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 501 entirely white passes. Removing those leaves 16,360 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 384899b comparison uses 12 functional, eight visual and two crash workers. The inventory, controls and per-file limits match the previous run. Scheduling and concurrent activity can affect timeouts.
- This run adds DOM traversal and append changes, CSS gap decorations, scoped registries, shadow parsing and slot assignment, aspect ratios and lazy document editing. Native and portable executables have different CPU flags.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.33 | 0.3.0-dev.40 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 213 | 213 | +0 | 278 | 306 | 104 |
| streams | 297 | 277 | 277 | +0 | 287 | 250 | 13 |
| fetch | 777 | 478 | 478 | +0 | 610 | 619 | 210 |
| xhr | 444 | 326 | 326 | +0 | 357 | 412 | 93 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 72 | +1 | 83 | 99 | 28 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 452 | 455 | +3 | 556 | 592 | 152 |
| html/canvas | 3,287 | 2,931 | 2,931 | +0 | 3,058 | 3,044 | 210 |
| html/semantics | 2,099 | 1,005 | 1,007 | +2 | 1,226 | 1,816 | 873 |
| html/syntax | 279 | 200 | 200 | +0 | 260 | 232 | 43 |
| css/css-conditional | 226 | 78 | 82 | +4 | 110 | 194 | 117 |
| css/selectors | 405 | 342 | 343 | +1 | 320 | 371 | 40 |
| css/css-grid | 744 | 426 | 432 | +6 | 329 | 649 | 223 |
| css/css-contain | 112 | 33 | 33 | +0 | 47 | 96 | 65 |
| css/css-typed-om | 340 | 213 | 213 | +0 | 245 | 211 | 50 |
| css/css-sizing | 260 | 114 | 120 | +6 | 133 | 198 | 89 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 265 | 265 | +0 | 277 | 309 | 55 |
| css/filter-effects | 41 | 18 | 18 | +0 | 17 | 38 | 20 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 51 | 50 | -1 | 57 | 102 | 53 |
| css/css-fonts | 173 | 101 | 101 | +0 | 88 | 140 | 46 |
| webmessaging | 170 | 119 | 119 | +0 | 144 | 159 | 47 |
| css/css-tables | 124 | 65 | 65 | +0 | 89 | 114 | 53 |
| css/css-counter-styles | 16 | 11 | 11 | +0 | 0 | 11 | 3 |
| css/css-align | 265 | 177 | 177 | +0 | 111 | 201 | 40 |
| css/css-gaps | 75 | 14 | 61 | +47 | 31 | 73 | 12 |
| custom-elements | 217 | 49 | 71 | +22 | 123 | 180 | 113 |
| shadow-dom | 148 | 62 | 83 | +21 | 119 | 135 | 60 |
| html/editing | 48 | 17 | 17 | +0 | 30 | 39 | 22 |
| intersection-observer | 167 | 65 | 65 | +0 | 100 | 135 | 73 |
| css/css-scroll-snap | 138 | 82 | 82 | +0 | 75 | 112 | 32 |
| css/css-scroll-anchoring | 69 | 58 | 58 | +0 | 55 | 67 | 10 |
| css/css-anchor-position | 270 | 73 | 75 | +2 | 35 | 251 | 180 |
| css/cssom-view | 233 | 95 | 95 | +0 | 150 | 191 | 100 |
| content-security-policy | 35 | 31 | 31 | +0 | 33 | 35 | 4 |
| css/css-multicol | 96 | 55 | 57 | +2 | 49 | 89 | 33 |
| css/css-break | 47 | 25 | 25 | +0 | 22 | 40 | 15 |
| html/browsers | 804 | 128 | 128 | +0 | 498 | 629 | 502 |

### Visual references

| Directory | Files | 0.3.0-dev.33 | 0.3.0-dev.40 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 24 | +1 | 15 | 23 | 0 |
| dom | 5 | 2 | 3 | +1 | 5 | 4 | 2 |
| html/canvas | 305 | 161 | 161 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 142 | 142 | +0 | 211 | 294 | 162 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 151 | 150 | -1 | 136 | 167 | 18 |
| css/selectors | 344 | 259 | 264 | +5 | 270 | 321 | 77 |
| css/css-grid | 1,719 | 682 | 685 | +3 | 760 | 958 | 295 |
| css/css-contain | 441 | 292 | 292 | +0 | 292 | 423 | 142 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 249 | 320 | +71 | 424 | 507 | 202 |
| css/CSS2 | 6,258 | 5,319 | 5,338 | +19 | 5,867 | 6,133 | 836 |
| css/css-text | 1,651 | 981 | 981 | +0 | 1,055 | 1,349 | 399 |
| css/filter-effects | 401 | 216 | 216 | +0 | 254 | 360 | 157 |
| css/css-writing-modes | 1,174 | 511 | 511 | +0 | 652 | 1,124 | 622 |
| css/css-backgrounds | 597 | 421 | 422 | +1 | 406 | 485 | 154 |
| css/css-transforms | 796 | 532 | 532 | +0 | 655 | 790 | 260 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-tables | 158 | 117 | 117 | +0 | 137 | 143 | 33 |
| css/css-counter-styles | 423 | 386 | 386 | +0 | 47 | 259 | 24 |
| css/css-align | 93 | 35 | 35 | +0 | 47 | 80 | 46 |
| css/css-gaps | 562 | 39 | 156 | +117 | 31 | 304 | 165 |
| custom-elements | 2 | 0 | 0 | +0 | 0 | 2 | 2 |
| shadow-dom | 25 | 8 | 12 | +4 | 21 | 25 | 13 |
| html/editing | 26 | 17 | 17 | +0 | 22 | 21 | 4 |
| intersection-observer | 1 | 0 | 0 | +0 | 1 | 1 | 1 |
| css/css-scroll-snap | 26 | 13 | 13 | +0 | 19 | 24 | 11 |
| css/css-scroll-anchoring | 4 | 0 | 0 | +0 | 0 | 4 | 4 |
| css/css-anchor-position | 242 | 72 | 72 | +0 | 19 | 212 | 151 |
| css/cssom-view | 11 | 8 | 8 | +0 | 10 | 11 | 3 |
| css/css-multicol | 469 | 265 | 262 | -3 | 227 | 459 | 198 |
| css/css-break | 1,098 | 373 | 373 | +0 | 139 | 926 | 568 |
| css/css-view-transitions | 317 | 6 | 6 | +0 | 16 | 298 | 293 |
| css/css-flexbox | 1,021 | 788 | 790 | +2 | 866 | 1,000 | 210 |

## Data

SHA-256 of the native Rust executable is `262cec3f00bd5437f0157f4b0ca288d69f5c05bb5cc2295faec6c34b856ea9b5`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.33/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
