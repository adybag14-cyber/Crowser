# Independent engine WPT results

Tested [Crowser 0.3.0-dev.85](https://github.com/adybag14-cyber/Crowser/commit/1454fd5562b2f59db004a16153786537a30304c4) on Linux x64 against Crowser 0.3.0-dev.79, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.79 | 0.3.0-dev.85 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 14,832 (68.4%) | 15,035 (69.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 17,068 (62.3%) | 17,088 (62.4%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,680 (99.9%) | 1,680 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 152 functional files.**

The combined goal requires a strict lead on both functional and visual totals. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,497 | 2,345 | +152 | 0 |
| Visual references | 2,755 | 3,435 | -680 | 681 |
| Crash checks | 0 | 2 | -2 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 213 | 10 | +203 | 14,202 | 4,508 | 1,982 | 833 |
| Visual references | 27 | 7 | +20 | 16,272 | 7,271 | 3,230 | 816 |
| Crash checks | 0 | 0 | +0 | 1,639 | 2 | 2 | 41 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,200 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,538,578 passing subtests of 1,608,097 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 503 entirely white passes. Removing those leaves 16,585 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 1454fd5 run used the same pinned files, controls, deadlines and worker counts as dev.79. Concurrent activity can affect timing.
- This build adds visibility and delay for observers, live storage estimates, baseline alignment, document URL and CSS fixes, and frame parser and referrer handling.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.79 | 0.3.0-dev.85 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 241 | 242 | +1 | 278 | 306 | 76 |
| streams | 297 | 278 | 278 | +0 | 287 | 250 | 12 |
| fetch | 777 | 491 | 490 | -1 | 610 | 619 | 202 |
| xhr | 444 | 353 | 352 | -1 | 357 | 412 | 72 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 16 |
| selection | 104 | 72 | 72 | +0 | 83 | 99 | 28 |
| eventsource | 111 | 107 | 107 | +0 | 108 | 105 | 4 |
| dom | 653 | 474 | 476 | +2 | 556 | 592 | 130 |
| html/canvas | 3,287 | 3,010 | 3,010 | +0 | 3,058 | 3,044 | 134 |
| html/semantics | 2,099 | 1,375 | 1,385 | +10 | 1,226 | 1,816 | 521 |
| html/syntax | 279 | 205 | 205 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 149 | 149 | +0 | 110 | 194 | 53 |
| css/selectors | 405 | 344 | 344 | +0 | 320 | 371 | 39 |
| css/css-grid | 744 | 433 | 443 | +10 | 329 | 649 | 212 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 243 | 248 | +5 | 245 | 211 | 17 |
| css/css-sizing | 260 | 121 | 121 | +0 | 133 | 198 | 88 |
| css/CSS2 | 75 | 50 | 50 | +0 | 68 | 72 | 23 |
| css/css-text | 370 | 266 | 277 | +11 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 52 | 58 | +6 | 61 | 82 | 25 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 81 | 81 | +0 | 57 | 102 | 22 |
| css/css-fonts | 173 | 107 | 118 | +11 | 88 | 140 | 34 |
| html/browsers | 804 | 353 | 359 | +6 | 498 | 629 | 319 |
| css/css-anchor-position | 270 | 78 | 78 | +0 | 35 | 251 | 177 |
| html/webappapis | 364 | 213 | 214 | +1 | 281 | 340 | 130 |

### Visual references

| Directory | Files | 0.3.0-dev.79 | 0.3.0-dev.85 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 24 | 24 | +0 | 15 | 23 | 0 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 164 | 164 | +0 | 219 | 195 | 78 |
| html/semantics | 319 | 180 | 180 | +0 | 211 | 294 | 125 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 265 | 265 | +0 | 270 | 321 | 76 |
| css/css-grid | 1,719 | 685 | 691 | +6 | 760 | 958 | 289 |
| css/css-contain | 441 | 313 | 313 | +0 | 292 | 423 | 124 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 322 | 322 | +0 | 424 | 507 | 200 |
| css/CSS2 | 6,258 | 5,338 | 5,338 | +0 | 5,867 | 6,133 | 836 |
| css/css-text | 1,651 | 981 | 986 | +5 | 1,055 | 1,349 | 394 |
| css/filter-effects | 401 | 217 | 217 | +0 | 254 | 360 | 156 |
| css/css-writing-modes | 1,174 | 511 | 511 | +0 | 652 | 1,124 | 622 |
| css/css-backgrounds | 597 | 425 | 424 | -1 | 406 | 485 | 153 |
| css/css-transforms | 796 | 578 | 578 | +0 | 655 | 790 | 214 |
| css/css-fonts | 376 | 155 | 168 | +13 | 221 | 311 | 166 |
| css/css-break | 1,098 | 373 | 373 | +0 | 139 | 926 | 568 |
| css/css-view-transitions | 317 | 72 | 72 | +0 | 16 | 298 | 233 |
| css/css-flexbox | 1,021 | 790 | 787 | -3 | 866 | 1,000 | 213 |

## Data

SHA-256 of the native Rust executable is `303d7a763725de9a2acacbf889e0d6e2df24e86736bb3ae598e88513f31b6733`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.79/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
