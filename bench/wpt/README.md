# Crowser, Blood and Chrome on Web Platform Tests

[0.3.4 results](0.3.4/README.md) · [Named subtests](0.3.4/SUBTESTS.md) · [Individual outcomes](0.3.4/subtests.jsonl.gz) · [Offline explorer](0.3.4/explorer.html)

The current comparison includes 130,328 URLs and 2,286,038 named subtests from [one pinned wpt.fyi run](dashboard/README.md). Download the explorer and the gzip archive together. Choose **Load subtest names** in the explorer to see individual checks within each URL.

[Changes since 0.3.3](0.3.4/CHANGES.md) count newly passing and lost checks separately, keeping the same Chrome inventory. [Encoding sensitivity](0.3.4/ENCODING.md) compares a fixed group of URLs with two and ten workers. See also the one-worker repeats for [Test262](0.3.4/DEADLINES.md) and [functional and visual losses](0.3.4/RECHECKS.md). The [packaged HTML parser check](0.3.4/PARSER.md) tests the actual Linux musl x64 downloads.

[0.3.3 archive](0.3.3/README.md) · [0.3.2 archive](0.3.2/README.md)

## Earlier 50,743-file selection

[Dev.85 results](0.3.0-dev.85/README.md) show Crowser ahead of Blood by 152 functional files. [Progress across versions](PROGRESS.md) lists each complete run. The tables below preserve the older release results.

Crowser falls short of Chromium on functional and visual tests. Crash checks have a narrower success condition. A browser can skip an unsupported feature and still return an image.

Each browser ran **50,743** IDs in the pinned [Blood Browser selection](https://github.com/context-dot-dev/blood-browser/blob/7930f96fe879378198cea02b83ea434246986418/tests/lab/wpt.json) at [WPT 38815ba2](https://github.com/web-platform-tests/wpt/tree/38815ba225aac5315b7a87d3f9e300f48053e2e7). This local comparison uses a custom runner with WPT's manifest, server, testharness scripts and references. It covers a subset of WPT and is separate from wpt.fyi.

| Group | IDs | Crowser 0.2.0 | Crowser 0.2.1 | Crowser 0.2.2 | Blood 0.1.1 | Chromium | Both 0.2.2 and Chromium |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 7,642 (35.2%) | 7,805 (36.0%) | 8,005 (36.9%) | 14,883 (68.6%) | 18,710 (86.3%) | 7,697 |
| Visual references | 27,375 | 10,074 (36.8%) | 9,984 (36.5%) | 9,984 (36.5%) | 17,768 (64.9%) | 23,543 (86.0%) | 9,445 |
| Crash checks | 1,682 | 1,677 (99.7%) | 1,677 (99.7%) | 1,676 (99.6%) | 1,682 (100.0%) | 1,641 (97.6%) | 1,635 |

## Interpreting the results

- A harness file passes only when the harness reports success, at least one subtest ran and every reported subtest passed. Crowser 0.2.2 and Chromium passed **7,694** files with equal reported subtest counts. Subtest names may still differ. Counting all reports including partial files, Crowser returned 595,453 passing subtests of 791,092 reported, and Chromium returned 1,630,912 of 1,656,810. Different totals make these unsuitable as a shared denominator.
- Visual references compare a browser's test image to its own reference images at 800 × 600 using manifest match rules and fuzzy tolerances. The pass totals include 916 plain white Crowser screenshots and 128 plain white Chromium screenshots. Some tests intentionally produce a blank page. Removing every white pass leaves 9,068 and 23,415 respectively.
- Crash checks count returned screenshots. Timeouts, navigation and capture errors also count as non-passes. The results cannot establish that one browser crashes less often in use.
- Every selected ID is present once per version. Counts include all errors and timeouts. The suites ran with concurrent jobs, so small differences can reflect scheduling and machine load. There is no speed comparison in this test.

## Results by outcome

| Group | Crowser only | Chromium only | Neither | Timeouts, Crowser / Chromium | Other errors, Crowser / Chromium |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 308 | 11,013 | 2,668 | 1,483 / 161 | 709 / 27 |
| Visual references | 539 | 14,098 | 3,293 | 445 / 17 | 1 / 3 |
| Crash checks | 41 | 6 | 0 | 4 / 23 | 2 / 18 |

Timeouts and errors are diagnostic subsets of non-passes. An unclassified process termination counts as an error. They exclude ordinary assertion and image mismatches.

## Comparing Crowser 0.2.2 and Blood 0.1.1

Both CLIs used the same per-process memory cap and timeout settings. The table counts paired file outcomes, including plain white visual passes. The last two columns show the number of files that also passed in Chromium.

| Group | Both | Crowser only | Blood only | Neither | Crowser + Chromium | Blood + Chromium |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 7,113 | 892 | 7,770 | 5,911 | 7,697 | 13,990 |
| Visual references | 8,328 | 1,656 | 9,440 | 7,951 | 9,445 | 17,361 |
| Crash checks | 1,676 | 0 | 6 | 0 | 1,635 | 1,641 |

Blood reported 1,264,257 passing subtests out of 1,359,848 reported. Its visual passes include 139 white screenshots. Dropping those leaves 17,629.

## Changes in Crowser

The table counts all pass transitions. A file that regressed from passing in 0.2.1 to failing in 0.2.2 offsets one newly passing file. The Chrome control is identical in both comparisons.

| Group | New pass | Lost pass | Net |
| --- | ---: | ---: | ---: |
| Functional files | 201 | 1 | +200 |
| Visual references | 0 | 0 | +0 |
| Crash checks | 0 | 1 | -1 |

The 0.2.1 and 0.2.2 visual results have identical passes, non-passes and white-image flags for every file. Timeout and error details can still differ.

The files below changed from passing to a non-pass in the final run.

- Functional files • `encoding/single-byte-decoder.any.html?XMLHttpRequest` • timeout
- Crash checks • `css/filter-effects/crashtests/fecomponenttransfer-tablevalues-crash.html` • error

### Largest net visual changes since 0.2.0

| Directory | 0.2.0 | 0.2.2 | Change | Chromium |
| --- | ---: | ---: | ---: | ---: |
| css/css-writing-modes | 294 | 121 | -173 | 1,124 |
| css/css-text | 865 | 738 | -127 | 1,349 |
| css/css-fonts | 263 | 152 | -111 | 311 |
| css/css-overflow | 231 | 175 | -56 | 365 |
| css/css-grid | 451 | 406 | -45 | 958 |
| css/CSS2 | 1,852 | 2,249 | +397 | 6,133 |
| css/selectors | 160 | 218 | +58 | 321 |
| css/mediaqueries | 9 | 41 | +32 | 56 |
| css/WOFF2 | 264 | 292 | +28 | 292 |
| css/css-color | 123 | 150 | +27 | 294 |

## Selected areas

These rows include encoding, selected CSS and font groups and the five largest remaining gaps in each of the functional and visual groups. The JSON includes every directory.

| Group | Directory | IDs | 0.2.1 | 0.2.2 | Blood | Chromium |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | encoding | 1,345 | 245 | 440 | 1,030 | 1,319 |
| Functional files | css/css-typed-om | 340 | 146 | 146 | 245 | 211 |
| Functional files | css/css-fonts | 173 | 79 | 79 | 88 | 140 |
| Functional files | css/CSS2 | 75 | 40 | 40 | 68 | 72 |
| Functional files | css/css-writing-modes | 86 | 40 | 40 | 61 | 82 |
| Functional files | html/semantics | 2,099 | 534 | 534 | 1,226 | 1,816 |
| Functional files | html/canvas | 3,287 | 1,950 | 1,951 | 3,058 | 3,044 |
| Functional files | html/browsers | 804 | 92 | 92 | 498 | 629 |
| Functional files | css/css-grid | 744 | 196 | 196 | 329 | 649 |
| Visual references | encoding | 4 | 4 | 4 | 4 | 4 |
| Visual references | css/css-typed-om | 5 | 4 | 4 | 5 | 5 |
| Visual references | css/css-fonts | 376 | 152 | 152 | 221 | 311 |
| Visual references | css/WOFF2 | 298 | 292 | 292 | 293 | 292 |
| Visual references | css/CSS2 | 6,258 | 2,249 | 2,249 | 5,867 | 6,133 |
| Visual references | css/css-writing-modes | 1,174 | 121 | 121 | 652 | 1,124 |
| Visual references | css/css-break | 1,098 | 30 | 30 | 139 | 926 |
| Visual references | css/css-text | 1,651 | 738 | 738 | 1,055 | 1,349 |
| Visual references | css/css-flexbox | 1,021 | 442 | 442 | 866 | 1,000 |

See the [0.2.0 and 0.2.1 comparison](https://github.com/adybag14-cyber/Crowser/tree/2d67f810329b26aaaf633a0be989cf7db64f2bc5/bench/wpt) for the earlier pass transitions.

The [0.2.1 vertical writing-mode example](../../tests/wpt/README.md#checking-a-changed-visual-result) shows why a visual match can change after enabling styles that were previously ignored.

The WOFF2 comparison covers 298 visual tests. Crowser 0.2.2 and Chromium shared 291 passes. Crowser alone passed 1 and Chromium alone passed 1. The shared count excludes passes unique to either browser.

## Reproduction and downloads

The [lab guide](../../tests/wpt/README.md) describes the network namespace, timeouts and secure test reruns. All five programs ran on Linux x86-64. The control used Chrome for Testing headless shell 151.0.7922.108. All Crowser versions used local Rust 1.99.0 native release builds. The distributed packages use portable CPU settings and are measured separately in the [speed benchmark](../PORTABLE.md).

- [Crowser 0.2.0 source](https://github.com/adybag14-cyber/Crowser/tree/628f68c3ec660c02a4d96867f5c1063e9676b1c0) · [directory totals](0.2.0/summary.json) · [per-file CSV, gzip](0.2.0/per-file.csv.gz)
- [Crowser 0.2.1 source](https://github.com/adybag14-cyber/Crowser/tree/3785830a95d19d1bd2a96d17263673b02374db8e) · [directory totals](0.2.1/summary.json) · [per-file CSV, gzip](0.2.1/per-file.csv.gz)
- [Crowser 0.2.2 source](https://github.com/adybag14-cyber/Crowser/tree/fea22f6f1a186e6a2c2cc820e580769ad28c3801) · [directory totals](0.2.2/summary.json) · [per-file CSV, gzip](0.2.2/per-file.csv.gz)
- [Blood release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1) · [directory totals](blood-0.1.1/summary.json) · [per-file CSV, gzip](blood-0.1.1/per-file.csv.gz)

The directory totals include SHA-256 hashes of each binary and the selected inventory. CSV rows record the full test ID, group, outcome for both browsers and reported subtest counts.
