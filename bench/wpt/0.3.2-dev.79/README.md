# All seven groups on the wpt.fyi inventory

Local test inventory covers **130,328 of 130,328 URLs**. The Chrome reference is [run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on Ubuntu 22.04. The independent headless browsers ran locally on Linux. No local results have been uploaded to wpt.fyi.

## Complete URLs

| Group | URLs | Crowser | Blood | Chrome | Crowser minus Blood | Crowser minus Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 22,351 | 21,123 | 34,931 | +1,228 | -12,580 |
| Test262 | 54,174 | 53,394 | 53,256 | 52,698 | +138 | +696 |
| Visual | 30,460 | 20,379 | 19,320 | 26,060 | +1,059 | -5,681 |
| Crash | 2,285 | 2,281 | 2,283 | 2,241 | -2 | +40 |
| Print | 467 | 267 | 227 | 419 | +40 | -152 |
| WebDriver | 727 | 222 | 522 | 548 | -300 | -326 |
| Accessibility | 301 | 299 | 0 | 251 | +299 | +48 |
| Total | 130,328 | 99,193 | 96,731 | 117,148 | +2,462 | -17,955 |

Crowser missed 7,017 URLs that Blood passed and 21,232 that Chrome passed. There were 21,986 distinct misses against either control.

An OK harness or protocol page must have at least one reported subtest and all must pass. Visual, print and crash pages use their own page outcome. Timeouts, skipped tests and unavailable results remain misses.

## Named subtests

Matching uses the exact URL, subtest name and occurrence index within duplicate names. Every browser is scored against the same list of names reported by Chrome. Additional local names are reported separately. A missing name earns zero on that list. The count of passing subtests includes passes on partially failing pages.

| Browser | Passed on Chrome list | Chrome list size | Missing names | Extra names | All local or published passes | All reports |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.2-dev.79 | 2,060,364 | 2,286,038 | 34,865 | 2,461 | 2,061,147 | 2,253,634 |
| Blood 0.1.12 | 1,704,888 | 2,286,038 | 378,163 | 3,198 | 1,706,749 | 1,911,073 |
| Chrome 159.0.8154.112 | 2,221,027 | 2,286,038 | 0 | 0 | 2,221,027 | 2,286,038 |

All three reported **1,891,830** matching subtests. Crowser passed 1,732,231, Blood 1,692,268 and Chrome 1,835,471 of those.

## Limitations

The published and local environments differ. The local CLI uses direct navigation for testharness, Test262, crash checks and screen references. The direct runner lacks a testdriver action bridge and HTTP/3 transport. Driver-dependent URLs remain flagged in the inventory. The print runner uses each browser’s own PDFs at 5 × 3 inches with half-inch margins and the same PDFium rasterizer. WebDriver and platform accessibility use upstream wptrunner in private namespaces.

| Browser | URL timeouts | URL errors and crashes | Skipped or unavailable URLs | Blank reference passes | Subtests with error, skip or no run |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser | 2,944 | 2,426 | 237 | 381 | 19,820 |
| Blood | 256 | 5,602 | 237 | 203 | 1,789 |
| Chrome | 484 | 384 | 386 | Unknown | 1,105 |

An accessibility fixture that cannot locate a platform application contributes no passes. A setup error alone does not test a role or property mapping.

[Every URL and outcome](urls.csv.gz) · [Build hashes and group totals](comparison.json)
