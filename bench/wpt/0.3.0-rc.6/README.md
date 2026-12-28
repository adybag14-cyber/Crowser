# Independent engine WPT results

Tested [Crowser 0.3.0-rc.6](https://github.com/adybag14-cyber/Crowser/commit/314ab4847722882eabb709be438e658e47c6b4b7) on Linux x64 against Crowser 0.3.0-dev.135, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.135 | 0.3.0-rc.6 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,459 (71.3%) | 15,902 (73.3%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,598 (67.9%) | 18,885 (69.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 1,019 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,923 | 1,904 | +1,019 | 0 |
| Visual references | 3,881 | 2,764 | +1,117 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 459 | 16 | +443 | 15,003 | 3,707 | 1,577 | 899 |
| Visual references | 292 | 5 | +287 | 18,009 | 5,534 | 2,577 | 876 |
| Crash checks | 0 | 0 | +0 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,458 | 17,629 | 23,415 | +829 |
| Remove every ID with an all-white pass in any engine | 26,920 | 18,454 | 17,477 | 23,147 | +977 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 15,000 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,547,429 passing subtests of 1,606,276 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 427 entirely white passes. Removing those leaves 18,458 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- This checkpoint uses the optimized 314ab48 binary, the same manifest and the archived controls. Concurrent development can affect timeouts.
- Changes since rc.3 include content visibility, target isolation, WebVTT, stylesheets and the blank navigation fix. It predates the backdrop, clipping, text and anchor work.
- The [new comparison](RECHECK.md) uses the two fresh control runs on the same IDs.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.135 | 0.3.0-rc.6 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 243 | +1 | 278 | 306 | 75 |
| streams | 297 | 278 | 279 | +1 | 287 | 250 | 11 |
| fetch | 777 | 504 | 514 | +10 | 610 | 619 | 178 |
| xhr | 444 | 351 | 403 | +52 | 357 | 412 | 27 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 12 |
| selection | 104 | 91 | 91 | +0 | 83 | 99 | 10 |
| eventsource | 111 | 107 | 109 | +2 | 108 | 105 | 2 |
| dom | 653 | 479 | 483 | +4 | 556 | 592 | 123 |
| html/canvas | 3,287 | 3,061 | 3,061 | +0 | 3,058 | 3,044 | 101 |
| html/semantics | 2,099 | 1,417 | 1,474 | +57 | 1,226 | 1,816 | 435 |
| html/syntax | 279 | 207 | 207 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 159 | 162 | +3 | 110 | 194 | 43 |
| css/selectors | 405 | 345 | 348 | +3 | 320 | 371 | 35 |
| css/css-grid | 744 | 485 | 532 | +47 | 329 | 649 | 123 |
| css/css-contain | 112 | 36 | 63 | +27 | 47 | 96 | 37 |
| css/css-typed-om | 340 | 252 | 252 | +0 | 245 | 211 | 14 |
| css/css-sizing | 260 | 127 | 141 | +14 | 133 | 198 | 68 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 278 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| html/browsers | 804 | 363 | 462 | +99 | 498 | 629 | 227 |
| css/css-anchor-position | 270 | 127 | 127 | +0 | 35 | 251 | 130 |
| html/webappapis | 364 | 215 | 239 | +24 | 281 | 340 | 107 |

### Visual references

| Directory | Files | 0.3.0-dev.135 | 0.3.0-rc.6 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 205 | 206 | +1 | 211 | 294 | 100 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 154 | +1 | 136 | 167 | 15 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 759 | 790 | +31 | 760 | 958 | 192 |
| css/css-contain | 441 | 316 | 330 | +14 | 292 | 423 | 108 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 355 | 366 | +11 | 424 | 507 | 156 |
| css/CSS2 | 6,258 | 5,454 | 5,457 | +3 | 5,867 | 6,133 | 717 |
| css/css-text | 1,651 | 1,062 | 1,062 | +0 | 1,055 | 1,349 | 321 |
| css/filter-effects | 401 | 217 | 216 | -1 | 254 | 360 | 155 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 430 | 454 | +24 | 406 | 485 | 126 |
| css/css-transforms | 796 | 666 | 672 | +6 | 655 | 790 | 120 |
| css/css-fonts | 376 | 167 | 168 | +1 | 221 | 311 | 167 |
| css/css-break | 1,098 | 511 | 564 | +53 | 139 | 926 | 369 |
| css/css-overflow | 732 | 200 | 202 | +2 | 236 | 365 | 175 |
| css/css-masking | 536 | 343 | 343 | +0 | 331 | 514 | 175 |
| css/css-flexbox | 1,021 | 808 | 828 | +20 | 866 | 1,000 | 172 |

## Data

SHA-256 of the native Rust executable is `ee7f087a38edc889adca8961b45f93f10017a56b94697cf837068b869641be7a`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.135/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
