# All seven groups on the wpt.fyi inventory

Local test inventory covers **130,328 of 130,328 URLs**. The Chrome reference is [run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on Ubuntu 22.04. The independent headless browsers ran locally on Linux. No local results have been uploaded to wpt.fyi.

## Complete URLs

| Group | URLs | Crowser | Blood | Chrome | Crowser minus Blood | Crowser minus Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 24,004 | 21,159 | 34,931 | +2,845 | -10,927 |
| Test262 | 54,174 | 53,467 | 53,250 | 52,698 | +217 | +769 |
| Visual | 30,460 | 20,521 | 19,300 | 26,060 | +1,221 | -5,539 |
| Crash | 2,285 | 2,281 | 2,279 | 2,241 | +2 | +40 |
| Print | 467 | 265 | 227 | 419 | +38 | -154 |
| WebDriver | 727 | 489 | 521 | 548 | -32 | -59 |
| Accessibility | 301 | 299 | 0 | 251 | +299 | +48 |
| Total | 130,328 | 101,326 | 96,736 | 117,148 | +4,590 | -15,822 |

Crowser missed 6,083 URLs that Blood passed and 19,463 that Chrome passed. There were 20,127 distinct misses against either control.

An OK harness or protocol page must have at least one reported subtest and all must pass. Visual, print and crash pages use their own page outcome. Timeouts, skipped tests and unavailable results remain misses.

## Named subtests

Matching uses the exact URL, subtest name and occurrence index within duplicate names. Every browser is scored against the same list of names reported by Chrome. Additional local names are reported separately. A missing name earns zero on that list. The count of passing subtests includes passes on partially failing pages.

| Browser | Passed on Chrome list | Chrome list size | Missing names | Extra names | All local or published passes | All reports |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.4 | 2,162,259 | 2,286,038 | 15,069 | 3,996 | 2,165,327 | 2,274,965 |
| Blood 0.1.14 | 1,675,389 | 2,286,038 | 405,050 | 3,192 | 1,677,244 | 1,884,180 |
| Chrome 159.0.8154.112 | 2,221,027 | 2,286,038 | 0 | 0 | 2,221,027 | 2,286,038 |

All three reported **1,877,524** matching subtests. Crowser passed 1,790,971, Blood 1,673,204 and Chrome 1,822,138 of those.

## Limitations

The published and local environments differ. The local CLI uses direct navigation for testharness, Test262, crash checks and screen references. The direct runner lacks a testdriver action bridge and HTTP/3 transport. Driver-dependent URLs remain flagged in the inventory. The print runner uses each browser’s own PDFs at 5 × 3 inches with half-inch margins and the same PDFium rasterizer. WebDriver and platform accessibility use upstream wptrunner in private namespaces.

| Browser | URL timeouts | URL errors and crashes | Skipped or unavailable URLs | Blank reference passes | Subtests with error, skip or no run |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser | 2,794 | 2,310 | 237 | 331 | 16,089 |
| Blood | 45 | 6,288 | 237 | 194 | 1,789 |
| Chrome | 484 | 384 | 386 | Unknown | 1,105 |

An accessibility fixture that cannot locate a platform application contributes no passes. A setup error alone does not test a role or property mapping.

[Every URL and outcome](urls.csv.gz) · [Build hashes and group totals](comparison.json)
