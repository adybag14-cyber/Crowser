# Independent engine WPT results

Tested [Crowser 0.3.0-rc.3](https://github.com/adybag14-cyber/Crowser/commit/1b2e9c72f6b9f14d92b92ee7a99b377cfd1883f2) on Linux x64 against Crowser 0.3.0-dev.135, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.135 | 0.3.0-rc.3 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,459 (71.3%) | 15,766 (72.7%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,598 (67.9%) | 18,812 (68.7%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,681 (99.9%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 883 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 2,832 | 1,949 | +883 | 0 |
| Visual references | 3,841 | 2,797 | +1,044 | 0 |
| Crash checks | 0 | 1 | -1 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 322 | 15 | +307 | 14,876 | 3,834 | 1,615 | 890 |
| Visual references | 225 | 11 | +214 | 17,941 | 5,602 | 2,610 | 871 |
| Crash checks | 0 | 1 | -1 | 1,640 | 1 | 1 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,385 | 17,629 | 23,415 | +756 |
| Remove every ID with an all-white pass in any engine | 26,920 | 18,381 | 17,477 | 23,147 | +904 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 14,873 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,546,766 passing subtests of 1,605,930 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 427 entirely white passes. Removing those leaves 18,385 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- This is an intermediate native checkpoint at 1b2e9c7, using the same ID list, deadlines and controls as dev.135. Concurrent development activity can affect timeouts.
- The run includes form data, frame, XHR, flex fragmentation, baseline, paint order and gap improvements. Later policy, controller and layout work is outside this snapshot.
- See [fresh controls](RECHECK.md) for the complete Blood and Chrome reruns. The result above retains the archived controls.
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.135 | 0.3.0-rc.3 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 243 | +1 | 278 | 306 | 75 |
| streams | 297 | 278 | 279 | +1 | 287 | 250 | 11 |
| fetch | 777 | 504 | 513 | +9 | 610 | 619 | 177 |
| xhr | 444 | 351 | 404 | +53 | 357 | 412 | 26 |
| websockets | 712 | 679 | 678 | -1 | 536 | 665 | 13 |
| selection | 104 | 91 | 91 | +0 | 83 | 99 | 10 |
| eventsource | 111 | 107 | 109 | +2 | 108 | 105 | 2 |
| dom | 653 | 479 | 482 | +3 | 556 | 592 | 124 |
| html/canvas | 3,287 | 3,061 | 3,061 | +0 | 3,058 | 3,044 | 101 |
| html/semantics | 2,099 | 1,417 | 1,453 | +36 | 1,226 | 1,816 | 456 |
| html/syntax | 279 | 207 | 207 | +0 | 260 | 232 | 42 |
| css/css-conditional | 226 | 159 | 159 | +0 | 110 | 194 | 46 |
| css/selectors | 405 | 345 | 348 | +3 | 320 | 371 | 35 |
| css/css-grid | 744 | 485 | 499 | +14 | 329 | 649 | 156 |
| css/css-contain | 112 | 36 | 36 | +0 | 47 | 96 | 63 |
| css/css-typed-om | 340 | 252 | 252 | +0 | 245 | 211 | 14 |
| css/css-sizing | 260 | 127 | 127 | +0 | 133 | 198 | 82 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 278 | +0 | 277 | 309 | 43 |
| css/filter-effects | 41 | 21 | 21 | +0 | 17 | 38 | 17 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| html/browsers | 804 | 363 | 461 | +98 | 498 | 629 | 228 |
| css/css-anchor-position | 270 | 127 | 127 | +0 | 35 | 251 | 130 |
| html/webappapis | 364 | 215 | 218 | +3 | 281 | 340 | 126 |

### Visual references

| Directory | Files | 0.3.0-dev.135 | 0.3.0-rc.3 | Net | Blood | Chromium | Missing Chromium passes |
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
| css/css-grid | 1,719 | 759 | 780 | +21 | 760 | 958 | 201 |
| css/css-contain | 441 | 316 | 316 | +0 | 292 | 423 | 122 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 355 | 355 | +0 | 424 | 507 | 167 |
| css/CSS2 | 6,258 | 5,454 | 5,454 | +0 | 5,867 | 6,133 | 720 |
| css/css-text | 1,651 | 1,062 | 1,062 | +0 | 1,055 | 1,349 | 321 |
| css/filter-effects | 401 | 217 | 216 | -1 | 254 | 360 | 155 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 430 | 432 | +2 | 406 | 485 | 144 |
| css/css-transforms | 796 | 666 | 670 | +4 | 655 | 790 | 122 |
| css/css-fonts | 376 | 167 | 168 | +1 | 221 | 311 | 167 |
| css/css-break | 1,098 | 511 | 564 | +53 | 139 | 926 | 369 |
| css/css-flexbox | 1,021 | 808 | 820 | +12 | 866 | 1,000 | 180 |
| css/css-overflow | 732 | 200 | 202 | +2 | 236 | 365 | 175 |
| css/css-masking | 536 | 343 | 343 | +0 | 331 | 514 | 175 |

## Data

SHA-256 of the native Rust executable is `7caf53b3b72e5f4ea324d96949582e3e3fa1bd9cb7c69e9ac4baaeed6ac511b3`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.135/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
