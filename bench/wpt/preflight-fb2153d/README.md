# 0.3.0 preflight at fb2153d

This is the first complete 0.3.0 build, before the final HTTP transport and rendering fixes. It was never published as a release. Its [twelve build and runtime jobs](https://github.com/adybag14-cyber/Crowser/actions/runs/52404517548) passed. The [controller matrix](protocol.json) reached 356/360 with defaults and 359/360 with local file access. A separate upstream MCP transport test failed on endpoint discovery and content negotiation. See the [work log](../../../WORKLOG.md) for the follow-up. The file-by-file [repeat](REGRESSIONS.md) retains all 46 lost passes.

## Independent engine WPT results

Tested [Crowser 0.3.0](https://github.com/adybag14-cyber/Crowser/commit/fb2153da60682965a6d2681bdd872265eed58aa1) on Linux x64 against Crowser 0.3.0-dev.135, Blood Browser 0.1.1 and Chrome for Testing headless shell 151.0.7922.108. The Rust browser runs independently. Chromium and Blood are separate controls. Every comparison uses the same 50,743 IDs in the [pinned selection](../../../tests/wpt/README.md), including failures and timeouts.

**Chromium parity remains open.**

| Suite | Files | 0.3.0-dev.135 | 0.3.0 | Blood | Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 15,459 (71.3%) | 16,390 (75.6%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual references | 27,375 | 18,598 (67.9%) | 19,160 (70.0%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,682 | 1,682 (100.0%) | 1,682 (100.0%) | 1,682 (100.0%) | 1,641 (97.6%) |

## Blood comparison

**Crowser leads Blood by 1,507 functional files.**

Both functional and visual totals lead Blood.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 3,216 | 1,709 | +1,507 | 0 |
| Visual references | 4,019 | 2,627 | +1,392 | 0 |
| Crash checks | 0 | 0 | +0 | n/a |

## File-by-file comparison

A new pass or lost pass is relative to the previous Rust build. The Chromium gap counts the files it passes that this build misses. The Blood column of that gap counts the subset where the original Blood browser also passed. Extra Rust passes do not cancel missing Chromium passes.

| Suite | New passes | Lost passes | Net | Both Rust and Chromium | Chromium gap | Of gap, Blood passes | Rust passes and Chromium misses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 942 | 11 | +931 | 15,372 | 3,338 | 1,405 | 1,018 |
| Visual references | 597 | 35 | +562 | 18,258 | 5,285 | 2,449 | 902 |
| Crash checks | 0 | 0 | +0 | 1,641 | 0 | 0 | 41 |

## Visual sensitivity to all-white matches

Some tests intentionally render an empty page. Two missing features can also produce identical white images. The main score counts all matches. These two additional comparisons leave the scoring rules unchanged.

| Comparison | IDs | Crowser | Blood | Chromium | Crowser minus Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Count only nonwhite passes for each engine | 27,375 | 18,740 | 17,629 | 23,415 | +1,111 |
| Remove every ID with an all-white pass in any engine | 26,927 | 18,733 | 17,480 | 23,153 | +1,253 |

## Scope and limitations

- Functional files require every reported subtest to pass and an OK harness status. Of the files shared with Chromium, 15,370 also reported the same subtest count. Equal counts cannot prove identical test names. The new engine reported 1,551,854 passing subtests of 1,606,680 reported. Chromium reported 1,630,912 of 1,656,810.
- Reference rendering compares each engine's screenshot with its own reference images. The Rust result includes 420 entirely white passes. Removing those leaves 18,740 other passes. Some references are intentionally empty.
- Crash checks only ask whether capture completes in budget. A missing feature can make a page easier to capture. These counts alone cannot establish stability.
- The 0.3.0 release uses the independent Rust engine. This full run uses the same source as the portable packages, built separately for the local CPU.
- [Fresh Blood and Chrome comparisons](RECHECK.md) keep every outcome of the new control runs. The tables here retain the archived controls to support comparisons with dev.135.
- This build adds changes to form controls, observers, cross-document transitions, canvas, line breaking, rendered text, frame documents, workers, modules and browser control since [rc.7](../0.3.0-rc.7/README.md).
- A custom runner drives real WPT files on a loopback server in a private Linux network. The same Chromium and Blood rows are reused from the previous comparison. Runs differ in scheduling and system load. This is a conformance comparison of a selection, independent of the earlier performance timings.

## Feature groups

The tables list the groups directly affected by the changes, plus the largest unclosed gaps. The downloadable files include every test outcome and all directory totals. Directory counts include all passes, including passes unique to one browser.

### Functional files

| Directory | Files | 0.3.0-dev.135 | 0.3.0 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 1,345 | 1,307 | 1,307 | +0 | 1,030 | 1,319 | 18 |
| workers | 345 | 242 | 268 | +26 | 278 | 306 | 52 |
| streams | 297 | 278 | 279 | +1 | 287 | 250 | 11 |
| fetch | 777 | 504 | 556 | +52 | 610 | 619 | 142 |
| xhr | 444 | 351 | 404 | +53 | 357 | 412 | 26 |
| websockets | 712 | 679 | 679 | +0 | 536 | 665 | 12 |
| selection | 104 | 91 | 92 | +1 | 83 | 99 | 9 |
| eventsource | 111 | 107 | 109 | +2 | 108 | 105 | 2 |
| dom | 653 | 479 | 502 | +23 | 556 | 592 | 104 |
| html/canvas | 3,287 | 3,061 | 3,163 | +102 | 3,058 | 3,044 | 71 |
| html/semantics | 2,099 | 1,417 | 1,564 | +147 | 1,226 | 1,816 | 375 |
| html/syntax | 279 | 207 | 209 | +2 | 260 | 232 | 41 |
| css/css-conditional | 226 | 159 | 162 | +3 | 110 | 194 | 43 |
| css/selectors | 405 | 345 | 352 | +7 | 320 | 371 | 31 |
| css/css-grid | 744 | 485 | 532 | +47 | 329 | 649 | 123 |
| css/css-contain | 112 | 36 | 63 | +27 | 47 | 96 | 37 |
| css/css-typed-om | 340 | 252 | 254 | +2 | 245 | 211 | 12 |
| css/css-sizing | 260 | 127 | 141 | +14 | 133 | 198 | 68 |
| css/CSS2 | 75 | 55 | 55 | +0 | 68 | 72 | 18 |
| css/css-text | 370 | 278 | 298 | +20 | 277 | 309 | 24 |
| css/filter-effects | 41 | 21 | 29 | +8 | 17 | 38 | 10 |
| css/css-writing-modes | 86 | 69 | 69 | +0 | 61 | 82 | 14 |
| css/css-backgrounds | 65 | 47 | 47 | +0 | 42 | 44 | 7 |
| css/css-transforms | 107 | 80 | 80 | +0 | 57 | 102 | 23 |
| css/css-fonts | 173 | 119 | 119 | +0 | 88 | 140 | 33 |
| html/browsers | 804 | 363 | 466 | +103 | 498 | 629 | 223 |
| html/webappapis | 364 | 215 | 239 | +24 | 281 | 340 | 107 |
| css/css-anchor-position | 270 | 127 | 158 | +31 | 35 | 251 | 100 |
| custom-elements | 217 | 90 | 97 | +7 | 123 | 180 | 91 |

### Visual references

| Directory | Files | 0.3.0-dev.135 | 0.3.0 | Net | Blood | Chromium | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| encoding | 4 | 4 | 4 | +0 | 4 | 4 | 0 |
| fetch | 8 | 5 | 5 | +0 | 6 | 7 | 2 |
| selection | 24 | 15 | 15 | +0 | 15 | 23 | 9 |
| dom | 5 | 3 | 3 | +0 | 5 | 4 | 2 |
| html/canvas | 305 | 201 | 201 | +0 | 219 | 195 | 56 |
| html/semantics | 319 | 205 | 206 | +1 | 211 | 294 | 100 |
| html/syntax | 22 | 11 | 11 | +0 | 16 | 22 | 11 |
| css/css-conditional | 172 | 153 | 153 | +0 | 136 | 167 | 16 |
| css/selectors | 344 | 267 | 267 | +0 | 270 | 321 | 74 |
| css/css-grid | 1,719 | 759 | 790 | +31 | 760 | 958 | 192 |
| css/css-contain | 441 | 316 | 329 | +13 | 292 | 423 | 108 |
| css/css-typed-om | 5 | 5 | 5 | +0 | 5 | 5 | 0 |
| css/css-sizing | 583 | 355 | 370 | +15 | 424 | 507 | 152 |
| css/CSS2 | 6,258 | 5,454 | 5,465 | +11 | 5,867 | 6,133 | 710 |
| css/css-text | 1,651 | 1,062 | 1,066 | +4 | 1,055 | 1,349 | 317 |
| css/filter-effects | 401 | 217 | 271 | +54 | 254 | 360 | 106 |
| css/css-writing-modes | 1,174 | 836 | 836 | +0 | 652 | 1,124 | 300 |
| css/css-backgrounds | 597 | 430 | 468 | +38 | 406 | 485 | 112 |
| css/css-transforms | 796 | 666 | 671 | +5 | 655 | 790 | 121 |
| css/css-fonts | 376 | 167 | 168 | +1 | 221 | 311 | 167 |
| css/css-break | 1,098 | 511 | 566 | +55 | 139 | 926 | 367 |
| css/css-overflow | 732 | 200 | 207 | +7 | 236 | 365 | 171 |
| css/css-flexbox | 1,021 | 808 | 831 | +23 | 866 | 1,000 | 171 |

## Data

SHA-256 of the native Rust executable is `d6fca53fe0ec1d9ae764d53930818c8e70faab52238f26f41aa1f0ac2abdef99`. The test build used opt-level 3, fat LTO, one codegen unit, abort on panic and target-cpu=native.

[File results (CSV, gzip)](per-file.csv.gz) · [All directory results (JSON)](summary.json) · [Previous Rust build](../0.3.0-dev.135/summary.json) · [Blood control](../blood-0.1.1/summary.json) · [Engine notes](../../../ENGINE.md)
