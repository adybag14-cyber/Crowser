# Independent engine WPT results

Tested [Crowser 0.3.0-rc.7](https://github.com/adybag14-cyber/Crowser/commit/499fef596ccc2471b08ed729f6def36df9d3f3c0) on Linux x64 against Crowser 0.3.0-rc.6, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-rc.6 | 0.3.0-rc.7 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,902 (73.3%) | 16,024 (73.9%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,885 (69.0%) | 19,150 (70.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 1,141 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,997 | 1,856 | +1,141 | 0 |
| Visual references | 4,017 | 2,635 | +1,382 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 127 | 5 | +122 | 15,119 | 3,591 | 1,531 | 905 |
| Visual references | 296 | 31 | +265 | 18,250 | 5,293 | 2,455 | 900 |
| Crash checks | 0 | 0 | +0 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,730 | 17,629 | 23,415 | +1,101 |
| Remove every ID with an all-white pass in any engine | 26,927 | 18,723 | 17,480 | 23,153 | +1,243 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 15,117 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,548,640 passing subtests of 1,606,510 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 420 entirely white passes. Removing those leaves 18,730 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The optimized build at 499fef5 includes SVG and CSS effects, anchor positioning, highlight painting, progressive responses and worker imports. Concurrent development can affect deadlines.
- This [comparison with fresh controls](RECHECK.md) predates the latest input, select, observer, event dispatch and module changes.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-rc.6 | 0.3.0-rc.7 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 243 | 262 | +19 | 278 | 306 | 56 |
| streams | 297 | 279 | 279 | +0 | 287 | 250 | 11 |
| fetch | 777 | 514 | 549 | +35 | 610 | 619 | 146 |
| xhr | 444 | 403 | 405 | +2 | 357 | 412 | 25 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 12 |
| selection | 104 | 91 | 92 | +1 | 83 | 99 | 9 |
| eventsource | 111 | 109 | 109 | +0 | 108 | 105 | 2 |
| dom | 653 | 483 | 483 | +0 | 556 | 592 | 123 |
| html/canvas | 3,287 | 3,061 | 3,061 | +0 | 3,058 | 3,044 | 101 |
| html/semantics | 2,099 | 1,474 | 1,479 | +5 | 1,226 | 1,816 | 430 |
| html/syntax | 279 | 207 | 207 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 162 | 162 | +0 | 110 | 194 | 43 |
| css/selectors | 405 | 348 | 348 | +0 | 320 | 371 | 35 |
| css/css-grid | 744 | 532 | 532 | +0 | 329 | 649 | 123 |
| css/css-contain | 112 | 63 | 63 | +0 | 47 | 96 | 37 |
| css/css-typed-om | 340 | 252 | 254 | +2 | 245 | 211 | 12 |
| css/css-sizing | 260 | 141 | 141 | +0 | 133 | 198 | 68 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 278 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 29 | +8 | 17 | 38 | 10 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| html/browsers | 804 | 462 | 460 | -2 | 498 | 629 | 229 |
| html/webappapis | 364 | 239 | 239 | +0 | 281 | 340 | 107 |
| css/css-anchor-position | 270 | 127 | 158 | +31 | 35 | 251 | 100 |

### Visual references

| Directory | Files | 0.3.0-rc.6 | 0.3.0-rc.7 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 206 | 206 | +0 | 211 | 294 | 100 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 154 | 153 | -1 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 790 | 790 | +0 | 760 | 958 | 192 |
| css/css-contain | 441 | 330 | 329 | -1 | 292 | 423 | 108 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 366 | 370 | +4 | 424 | 507 | 152 |
| css/CSS2 | 6,258 | 5,457 | 5,465 | +8 | 5,867 | 6,133 | 710 |
| css/css-text | 1,651 | 1,062 | 1,065 | +3 | 1,055 | 1,349 | 318 |
| css/filter-effects | 401 | 216 | 271 | +55 | 254 | 360 | 106 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 454 | 468 | +14 | 406 | 485 | 112 |
| css/css-transforms | 796 | 672 | 671 | -1 | 655 | 790 | 121 |
| css/css-fonts | 376 | 168 | 168 | +0 | 221 | 311 | 167 |
| css/css-break | 1,098 | 564 | 566 | +2 | 139 | 926 | 367 |
| css/css-overflow | 732 | 202 | 206 | +4 | 236 | 365 | 172 |
| css/css-flexbox | 1,021 | 828 | 828 | +0 | 866 | 1,000 | 172 |

## Data

SHA-256 of the native Rust executable is `6a430e993f47cbfb0f8c90cc3eb818cb025079e101952829ff8dc8f2f22b1fe2`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-rc.6/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
