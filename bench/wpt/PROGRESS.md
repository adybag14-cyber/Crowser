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
| [Blood 0.1.1](blood-0.1.1/summary.json) | 14,883 | 17,768 | 139 | 1,682 |
| Chromium 151.0.7922.108 | 18,710 | 23,543 | 128 | 1,641 |

## Blood comparison

The goal requires a strict lead on both functional and visual totals. A tie is insufficient. Crash checks are separate.

| Suite | Crowser only | Blood only | Net | More passes to lead |
| --- | ---: | ---: | ---: | ---: |
| Functional files | 1,185 | 4,458 | -3,273 | 3,274 |
| Visual references | 1,614 | 5,848 | -4,234 | 4,235 |
| Crash checks | 0 | 7 | -7 | n/a |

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

## What remains

A pass unique to Crowser cannot compensate for a missing Chromium pass. The counter below further distinguishes features lost from the original implementation from behaviour neither independent browser implements successfully. This is an outcome comparison. Test infrastructure differences and timeouts can also cause a mismatch.

- Functional files still miss **7,555** Chromium passes. Blood passes 3,878 of these. Crowser has 455 passes that Chromium lacks.
- Visual references still miss **10,539** Chromium passes. Blood passes 5,563 of these. Crowser has 530 passes that Chromium lacks.
- Crash checks still miss **7** Chromium passes. Blood passes 7 of these. Crowser has 41 passes that Chromium lacks.

The engines both passed 11,155 functional files. They reported an equal subtest count on 11,151 of these. Comparing totals cannot establish equal subtest identity. References compare an engine with its own expected rendering. White matches and crash-only checks are weak evidence of feature support.

## Largest remaining groups

### Functional files

| Group | Missing Chromium passes | Of these, Blood passes | New vs 0.2.2 | Lost vs 0.2.2 |
| --- | ---: | ---: | ---: | ---: |
| html/semantics/embedded-content | 454 | 160 | 29 | 8 |
| html/semantics/scripting-1 | 284 | 152 | 26 | 1 |
| html/browsers/browsing-the-web | 239 | 148 | 8 | 0 |
| css/css-anchor-position | 209 | 14 | 0 | 0 |
| html/semantics/forms | 167 | 106 | 123 | 0 |
| websockets | 148 | 44 | 4 | 0 |
| css/css-conditional/container-queries | 121 | 44 | 61 | 0 |
| css/cssom-view | 117 | 76 | 4 | 0 |
| css/cssom | 116 | 81 | 4 | 0 |
| html/canvas/offscreen | 115 | 88 | 582 | 8 |
| html/canvas/element | 108 | 76 | 344 | 0 |
| css/css-grid/alignment | 102 | 16 | 136 | 1 |
| xhr | 99 | 67 | 40 | 2 |
| html/cross-origin-opener-policy | 98 | 8 | 0 | 0 |
| html/browsers/origin | 91 | 60 | 2 | 0 |

### Visual references

| Group | Missing Chromium passes | Of these, Blood passes | New vs 0.2.2 | Lost vs 0.2.2 |
| --- | ---: | ---: | ---: | ---: |
| css/css-writing-modes | 676 | 346 | 284 | 19 |
| css/css-break | 394 | 47 | 21 | 1 |
| css/css-multicol | 344 | 143 | 25 | 1 |
| css/css-text/white-space | 254 | 164 | 27 | 12 |
| css/css-break/flexbox | 253 | 22 | 15 | 0 |
| css/css-view-transitions | 248 | 5 | 1 | 0 |
| css/css-shapes/shape-outside | 214 | 112 | 4 | 0 |
| css/css-flexbox | 213 | 165 | 279 | 11 |
| css/CSS2/normal-flow | 202 | 122 | 290 | 9 |
| css/css-anchor-position | 198 | 6 | 6 | 2 |
| css/filter-effects | 193 | 106 | 23 | 25 |
| css/css-contain | 185 | 89 | 26 | 16 |
| css/css-fonts | 166 | 100 | 1 | 1 |
| css/CSS2/text | 162 | 153 | 39 | 9 |
| css/css-transforms | 160 | 148 | 157 | 25 |

## Reproduction

Run `python3 tests/wpt/history.py --through 0.3.0-dev.7` from the checkout to validate and compare the published results. The [driver and setup](../../tests/wpt/README.md) describe the pinned WPT checkout, custom runner and origin configuration. Linux x64 runs differ in system load and scheduling. The [engine notes](../../ENGINE.md) explain the scope of the Rust port.
