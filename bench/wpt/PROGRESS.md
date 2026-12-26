# Independent browser progress

All rows use the [same selection](../../tests/wpt/README.md) of 50,743 Web Platform Test IDs. The first Rust release in this table is the baseline for the engine work. The Chromium and Blood executables are controls. Neither participates in rendering or executing pages for Crowser.

## Passed files

| Engine | Functional / 21,686 | Visual / 27,375 | White visual passes | Crash / 1,682 |
| --- | ---: | ---: | ---: | ---: |
| [Crowser 0.2.2](README.md) | 8,005 | 9,984 | 916 | 1,676 |
| [Crowser 0.3.0-dev](0.3.0-dev/README.md) | 10,144 | 11,953 | 638 | 1,676 |
| [Crowser 0.3.0-dev.2](0.3.0-dev.2/README.md) | 10,892 | 12,539 | 635 | 1,676 |
| [Crowser 0.3.0-dev.3](0.3.0-dev.3/README.md) | 11,036 | 12,985 | 592 | 1,676 |
| [Crowser 0.3.0-dev.5](0.3.0-dev.5/README.md) | 11,052 | 12,985 | 592 | 1,676 |
| [Crowser 0.3.0-dev.7](0.3.0-dev.7/README.md) | 11,610 | 13,534 | 594 | 1,675 |
| [Crowser 0.3.0-dev.8](0.3.0-dev.8/README.md) | 11,774 | 14,224 | 485 | 1,678 |
| [Crowser 0.3.0-dev.9](0.3.0-dev.9/README.md) | 11,884 | 14,397 | 489 | 1,678 |
| [Crowser 0.3.0-dev.11](0.3.0-dev.11/README.md) | 12,150 | 14,648 | 501 | 1,678 |
| [Crowser 0.3.0-dev.12](0.3.0-dev.12/README.md) | 12,265 | 14,887 | 501 | 1,678 |
| [Blood 0.1.1](blood-0.1.1/summary.json) | 14,883 | 17,768 | 139 | 1,682 |
| Chromium 151.0.7922.108 | 18,710 | 23,543 | 128 | 1,641 |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,331 | 3,949 | -2,618 | 2,619 |
| Visual references | 1,626 | 4,507 | -2,881 | 2,882 |
| Crash checks | 0 | 4 | -4 | n/a |

## Gained and lost since each preceding checkpoint

| Version | Suite | Gained | Lost | Net | Missing Chromium passes | Also passed by Blood |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 0.3.0-dev | Functional files | 2,189 | 50 | +2,139 | 8,928 | 5,093 |
| 0.3.0-dev | Visual references | 2,795 | 826 | +1,969 | 12,054 | 6,932 |
| 0.3.0-dev | Crash checks | 0 | 0 | +0 | 6 | 6 |
| 0.3.0-dev.2 | Functional files | 817 | 69 | +748 | 8,215 | 4,422 |
| 0.3.0-dev.2 | Visual references | 672 | 86 | +586 | 11,475 | 6,367 |
| 0.3.0-dev.2 | Crash checks | 1 | 1 | +0 | 6 | 6 |
| 0.3.0-dev.3 | Functional files | 150 | 6 | +144 | 8,073 | 4,291 |
| 0.3.0-dev.3 | Visual references | 707 | 261 | +446 | 11,080 | 5,991 |
| 0.3.0-dev.3 | Crash checks | 0 | 0 | +0 | 6 | 6 |
| 0.3.0-dev.5 | Functional files | 24 | 8 | +16 | 8,057 | 4,275 |
| 0.3.0-dev.5 | Visual references | 0 | 0 | +0 | 11,080 | 5,991 |
| 0.3.0-dev.5 | Crash checks | 0 | 0 | +0 | 6 | 6 |
| 0.3.0-dev.7 | Functional files | 567 | 9 | +558 | 7,555 | 3,878 |
| 0.3.0-dev.7 | Visual references | 620 | 71 | +549 | 10,539 | 5,563 |
| 0.3.0-dev.7 | Crash checks | 0 | 1 | -1 | 7 | 7 |
| 0.3.0-dev.8 | Functional files | 189 | 25 | +164 | 7,440 | 3,766 |
| 0.3.0-dev.8 | Visual references | 981 | 291 | +690 | 9,834 | 4,862 |
| 0.3.0-dev.8 | Crash checks | 3 | 0 | +3 | 4 | 4 |
| 0.3.0-dev.9 | Functional files | 124 | 14 | +110 | 7,347 | 3,682 |
| 0.3.0-dev.9 | Visual references | 181 | 8 | +173 | 9,662 | 4,737 |
| 0.3.0-dev.9 | Crash checks | 0 | 0 | +0 | 4 | 4 |
| 0.3.0-dev.11 | Functional files | 276 | 10 | +266 | 7,103 | 3,545 |
| 0.3.0-dev.11 | Visual references | 265 | 14 | +251 | 9,413 | 4,507 |
| 0.3.0-dev.11 | Crash checks | 0 | 0 | +0 | 4 | 4 |
| 0.3.0-dev.12 | Functional files | 124 | 9 | +115 | 6,989 | 3,441 |
| 0.3.0-dev.12 | Visual references | 344 | 105 | +239 | 9,207 | 4,272 |
| 0.3.0-dev.12 | Crash checks | 0 | 0 | +0 | 4 | 4 |

## What remains

A pass unique to Crowser cannot compensate for a missing Chromium pass. The counter below further distinguishes features lost from the original implementation from behaviour neither independent browser implements successfully. This is an outcome comparison. Test infrastructure differences and timeouts can also cause a mismatch.

- Functional files still miss **6,989** Chromium passes. Blood passes 3,441 of these. Crowser has 544 passes that Chromium lacks.
- Visual references still miss **9,207** Chromium passes. Blood passes 4,272 of these. Crowser has 551 passes that Chromium lacks.
- Crash checks still miss **4** Chromium passes. Blood passes 4 of these. Crowser has 41 passes that Chromium lacks.

The engines both passed 11,721 functional files. They reported an equal subtest count on 11,717 of these. Comparing totals cannot establish equal subtest identity. References compare an engine with its own expected rendering. White matches and crash-only checks are weak evidence of feature support.

## Largest remaining groups

### Functional files

| Group | Missing Chromium passes | Of these, Blood passes | New vs 0.2.2 | Lost vs 0.2.2 |
| --- | ---: | ---: | ---: | ---: |
| html/semantics/embedded-content | 451 | 157 | 32 | 8 |
| html/semantics/scripting-1 | 254 | 126 | 65 | 1 |
| html/browsers/browsing-the-web | 239 | 148 | 8 | 0 |
| css/css-anchor-position | 208 | 13 | 1 | 0 |
| html/semantics/forms | 146 | 90 | 145 | 0 |
| css/css-conditional/container-queries | 116 | 41 | 66 | 0 |
| css/cssom | 116 | 81 | 4 | 0 |
| css/cssom-view | 116 | 75 | 6 | 0 |
| html/canvas/offscreen | 115 | 88 | 610 | 8 |
| css/css-grid/alignment | 110 | 21 | 128 | 1 |
| websockets | 109 | 5 | 44 | 0 |
| html/canvas/element | 108 | 76 | 358 | 0 |
| html/cross-origin-opener-policy | 98 | 8 | 0 | 0 |
| html/browsers/origin | 91 | 60 | 2 | 0 |
| xhr | 91 | 61 | 46 | 0 |

### Visual references

| Group | Missing Chromium passes | Of these, Blood passes | New vs 0.2.2 | Lost vs 0.2.2 |
| --- | ---: | ---: | ---: | ---: |
| css/css-writing-modes | 601 | 298 | 351 | 10 |
| css/css-break | 388 | 43 | 27 | 1 |
| css/css-multicol | 338 | 139 | 31 | 1 |
| css/css-break/flexbox | 253 | 22 | 15 | 0 |
| css/css-view-transitions | 248 | 5 | 1 | 0 |
| css/css-shapes/shape-outside | 212 | 110 | 6 | 0 |
| css/css-flexbox | 198 | 154 | 295 | 12 |
| css/css-anchor-position | 197 | 6 | 6 | 1 |
| css/css-fonts | 164 | 98 | 6 | 2 |
| css/filter-effects | 160 | 99 | 73 | 41 |
| css/CSS2/normal-flow | 159 | 79 | 329 | 5 |
| css/css-gaps/grid | 159 | 0 | 3 | 0 |
| css/css-transforms | 150 | 138 | 166 | 24 |
| css/css-pseudo | 138 | 63 | 21 | 33 |
| css/css-text/white-space | 129 | 51 | 151 | 12 |

## Reproduction

Run `python3 tests/wpt/history.py --through 0.3.0-dev.12` from the checkout to validate and compare the published results. The [driver and setup](../../tests/wpt/README.md) describe the pinned WPT checkout, custom runner and origin configuration. Linux x64 runs differ in system load and scheduling. The [engine notes](../../ENGINE.md) explain the scope of the Rust port.
