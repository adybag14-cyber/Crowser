# All seven groups on the wpt.fyi inventory

Local test inventory covers **130,328 of 130,328 URLs**. The Chrome reference is [run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on Ubuntu 22.04. The independent headless browsers ran locally on Linux. No local results have been uploaded to wpt.fyi.

## Complete URLs

| Group | URLs | Crowser | Blood | Chrome | Crowser minus Blood | Crowser minus Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 23,897 | 21,527 | 34,931 | +2,370 | -11,034 |
| Test262 | 54,174 | 53,476 | 53,258 | 52,698 | +218 | +778 |
| Visual | 30,460 | 20,514 | 19,391 | 26,060 | +1,123 | -5,546 |
| Crash | 2,285 | 2,281 | 2,283 | 2,241 | -2 | +40 |
| Print | 467 | 265 | 226 | 419 | +39 | -154 |
| WebDriver | 727 | 489 | 522 | 548 | -33 | -59 |
| Accessibility | 301 | 299 | 0 | 251 | +299 | +48 |
| Total | 130,328 | 101,221 | 97,207 | 117,148 | +4,014 | -15,927 |

Crowser missed 6,250 URLs that Blood passed and 19,551 that Chrome passed. There were 20,235 distinct misses against either control.

An OK harness or protocol page must have at least one reported subtest and all must pass. Visual, print and crash pages use their own page outcome. Timeouts, skipped tests and unavailable results remain misses.

## Named subtests

Matching uses the exact URL, subtest name and occurrence index within duplicate names. Every browser is scored against the same list of names reported by Chrome. Additional local names are reported separately. A missing name earns zero on that list. The count of passing subtests includes passes on partially failing pages.

| Browser | Passed on Chrome list | Chrome list size | Missing names | Extra names | All local or published passes | All reports |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.3 | 2,159,143 | 2,286,038 | 14,812 | 3,996 | 2,162,211 | 2,275,222 |
| Blood 0.1.12 | 2,019,385 | 2,286,038 | 55,760 | 3,201 | 2,021,246 | 2,233,479 |
| Chrome 159.0.8154.112 | 2,221,027 | 2,286,038 | 0 | 0 | 2,221,027 | 2,286,038 |

All three reported **2,226,789** matching subtests. Crowser passed 2,135,914, Blood 2,017,188 and Chrome 2,169,425 of those.

## Limitations

The published and local environments differ. The local CLI uses direct navigation for testharness, Test262, crash checks and screen references. The direct runner lacks a testdriver action bridge and HTTP/3 transport. Driver-dependent URLs remain flagged in the inventory. The print runner uses each browser’s own PDFs at 5 × 3 inches with half-inch margins and the same PDFium rasterizer. WebDriver and platform accessibility use upstream wptrunner in private namespaces.

| Browser | URL timeouts | URL errors and crashes | Skipped or unavailable URLs | Blank reference passes | Subtests with error, skip or no run |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser | 2,812 | 2,258 | 237 | 331 | 16,168 |
| Blood | 50 | 5,326 | 237 | 203 | 1,792 |
| Chrome | 484 | 384 | 386 | Unknown | 1,105 |

An accessibility fixture that cannot locate a platform application contributes no passes. A setup error alone does not test a role or property mapping.

[Every URL and outcome](urls.csv.gz) · [Build hashes and group totals](comparison.json)
