# All seven groups on the wpt.fyi inventory

Local test inventory covers **130,328 of 130,328 URLs**. The Chrome reference is [run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on Ubuntu 22.04. The independent headless browsers ran locally on Linux. No local results have been uploaded to wpt.fyi.

## Complete URLs

| Group | URLs | Crowser | Blood | Chrome | Crowser minus Blood | Crowser minus Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 22,710 | 21,123 | 34,931 | +1,587 | -12,221 |
| Test262 | 54,174 | 53,478 | 53,256 | 52,698 | +222 | +780 |
| Visual | 30,460 | 20,446 | 19,320 | 26,060 | +1,126 | -5,614 |
| Crash | 2,285 | 2,281 | 2,283 | 2,241 | -2 | +40 |
| Print | 467 | 266 | 227 | 419 | +39 | -153 |
| WebDriver | 727 | 222 | 522 | 548 | -300 | -326 |
| Accessibility | 301 | 299 | 0 | 251 | +299 | +48 |
| Total | 130,328 | 99,702 | 96,731 | 117,148 | +2,971 | -17,446 |

Crowser missed 6,794 URLs that Blood passed and 20,802 that Chrome passed. There were 21,555 distinct misses against either control.

An OK harness or protocol page must have at least one reported subtest and all must pass. Visual, print and crash pages use their own page outcome. Timeouts, skipped tests and unavailable results remain misses.

## Named subtests

Matching uses the exact URL, subtest name and occurrence index within duplicate names. Every browser is scored against the same list of names reported by Chrome. Additional local names are reported separately. A missing name earns zero on that list. The count of passing subtests includes passes on partially failing pages.

| Browser | Passed on Chrome list | Chrome list size | Missing names | Extra names | All local or published passes | All reports |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.2 | 2,064,574 | 2,286,038 | 32,044 | 2,615 | 2,065,536 | 2,256,609 |
| Blood 0.1.12 | 1,704,888 | 2,286,038 | 378,163 | 3,198 | 1,706,749 | 1,911,073 |
| Chrome 159.0.8154.112 | 2,221,027 | 2,286,038 | 0 | 0 | 2,221,027 | 2,286,038 |

All three reported **1,893,914** matching subtests. Crowser passed 1,735,355, Blood 1,693,745 and Chrome 1,837,552 of those.

## Limitations

The published and local environments differ. The local CLI uses direct navigation for testharness, Test262, crash checks and screen references. The direct runner lacks a testdriver action bridge and HTTP/3 transport. Driver-dependent URLs remain flagged in the inventory. The print runner uses each browser’s own PDFs at 5 × 3 inches with half-inch margins and the same PDFium rasterizer. WebDriver and platform accessibility use upstream wptrunner in private namespaces.

| Browser | URL timeouts | URL errors and crashes | Skipped or unavailable URLs | Blank reference passes | Subtests with error, skip or no run |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser | 2,872 | 2,393 | 237 | 344 | 19,723 |
| Blood | 256 | 5,602 | 237 | 203 | 1,789 |
| Chrome | 484 | 384 | 386 | Unknown | 1,105 |

An accessibility fixture that cannot locate a platform application contributes no passes. A setup error alone does not test a role or property mapping.

[Every URL and outcome](urls.csv.gz) · [Build hashes and group totals](comparison.json)
