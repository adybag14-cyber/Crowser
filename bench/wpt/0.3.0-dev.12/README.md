# Independent engine WPT results

Tested [Crowser 0.3.0-dev.12](https://github.com/adybag14-cyber/Crowser/commit/2b105b1e5372db86211e02e8f5233d8cd746ff71) on Linux x64 against Crowser 0.3.0-dev.11, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.11 | 0.3.0-dev.12 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 12,150 (56.0%) | 12,265 (56.6%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 14,648 (53.5%) | 14,887 (54.4%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,678 (99.8%) | 1,678 (99.8%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,331 | 3,949 | -2,618 | 2,619 |
| Visual references | 1,626 | 4,507 | -2,881 | 2,882 |
| Crash checks | 0 | 4 | -4 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 124 | 9 | +115 | 11,721 | 6,989 | 3,441 | 544 |
| Visual references | 344 | 105 | +239 | 14,336 | 9,207 | 4,272 | 551 |
| Crash checks | 0 | 0 | +0 | 1,637 | 4 | 4 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 11,717 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,434,073 passing subtests of 1,538,633 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 501 entirely white passes. Removing those leaves 14,386 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 2b105b1 run uses 12 functional, eight visual and two crash workers under the same limits as 79dc205. Concurrent builds and scheduling can affect timeouts.
- This build includes live table collections, direction and language inheritance, stylesheet decoding, relative selector invalidation and SVG background sizing. The subsequent float, scroll and canvas changes are outside this comparison.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.11 | 0.3.0-dev.12 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 197 | 197 | +0 | 278 | 306 | 120 |
| streams | 297 | 270 | 270 | +0 | 287 | 250 | 20 |
| fetch | 777 | 469 | 467 | -2 | 610 | 619 | 221 |
| xhr | 444 | 323 | 324 | +1 | 357 | 412 | 95 |
| websockets | 712 | 531 | 531 | +0 | 536 | 665 | 156 |
| selection | 104 | 71 | 71 | +0 | 83 | 99 | 29 |
| eventsource | 111 | 106 | 106 | +0 | 108 | 105 | 5 |
| dom | 653 | 412 | 417 | +5 | 556 | 592 | 189 |
| html/canvas | 3,287 | 2,911 | 2,911 | +0 | 3,058 | 3,044 | 224 |
| html/semantics | 2,099 | 772 | 803 | +31 | 1,226 | 1,816 | 1,047 |
| html/syntax | 279 | 196 | 198 | +2 | 260 | 232 | 44 |
| css/css-conditional | 226 | 75 | 75 | +0 | 110 | 194 | 124 |
| css/selectors | 405 | 292 | 340 | +48 | 320 | 371 | 42 |
| css/css-grid | 744 | 401 | 401 | +0 | 329 | 649 | 254 |
| css/css-contain | 112 | 30 | 30 | +0 | 47 | 96 | 68 |
| css/css-typed-om | 340 | 175 | 175 | +0 | 245 | 211 | 68 |
| css/css-sizing | 260 | 114 | 114 | +0 | 133 | 198 | 95 |
| css/CSS2 | 75 | 48 | 48 | +0 | 68 | 72 | 25 |
| css/css-text | 370 | 264 | 264 | +0 | 277 | 309 | 56 |
| css/filter-effects | 41 | 17 | 17 | +0 | 17 | 38 | 21 |
| css/css-writing-modes | 86 | 52 | 52 | +0 | 61 | 82 | 31 |
| css/css-backgrounds | 65 | 44 | 44 | +0 | 42 | 44 | 9 |
| css/css-transforms | 107 | 51 | 51 | +0 | 57 | 102 | 52 |
| css/css-fonts | 173 | 100 | 101 | +1 | 88 | 140 | 46 |
| html/browsers | 804 | 107 | 107 | +0 | 498 | 629 | 523 |
| css/css-anchor-position | 270 | 22 | 22 | +0 | 35 | 251 | 230 |

### Visual references

| Directory | Files | 0.3.0-dev.11 | 0.3.0-dev.12 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 23 | 23 | +0 | 15 | 23 | 1 |
| dom | 5 | 2 | 2 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 160 | 160 | +0 | 219 | 195 | 79 |
| html/semantics | 319 | 137 | 137 | +0 | 211 | 294 | 167 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 150 | 150 | +0 | 136 | 167 | 18 |
| css/selectors | 344 | 214 | 257 | +43 | 270 | 321 | 84 |
| css/css-grid | 1,719 | 672 | 672 | +0 | 760 | 958 | 311 |
| css/css-contain | 441 | 298 | 297 | -1 | 292 | 423 | 136 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 247 | 247 | +0 | 424 | 507 | 272 |
| css/CSS2 | 6,258 | 4,915 | 5,029 | +114 | 5,867 | 6,133 | 1,144 |
| css/css-text | 1,651 | 923 | 941 | +18 | 1,055 | 1,349 | 438 |
| css/filter-effects | 401 | 211 | 211 | +0 | 254 | 360 | 160 |
| css/css-writing-modes | 1,174 | 463 | 464 | +1 | 652 | 1,124 | 669 |
| css/css-backgrounds | 597 | 262 | 410 | +148 | 406 | 485 | 166 |
| css/css-transforms | 796 | 526 | 526 | +0 | 655 | 790 | 266 |
| css/css-fonts | 376 | 155 | 155 | +0 | 221 | 311 | 178 |
| css/css-break | 1,098 | 80 | 80 | +0 | 139 | 926 | 848 |
| css/css-multicol | 469 | 113 | 113 | +0 | 227 | 459 | 348 |
| css/css-view-transitions | 317 | 6 | 6 | +0 | 16 | 298 | 293 |
| css/css-gaps | 562 | 32 | 32 | +0 | 31 | 304 | 272 |

## Data

SHA-256 of the native Rust executable is `25b90e019ea8f42fee9f2896b2f9bde1e1b68d27875c3cc5b09b28eab9423692`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.11/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
