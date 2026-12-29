# Fresh browser controls for Crowser 0.3.1-dev.11

This comparison pairs each Crowser file with fresh runs of both reference browsers. The [release report](README.md) uses the archived controls to keep historical comparisons consistent.

| WPT group | Files | Crowser | Blood 0.1.1 | Chrome 151 | Crowser minus Blood | Crowser minus Chrome | Chrome passes missed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 16,537 | 14,866 | 18,723 | +1,671 | -2,186 | 3,208 |
| Visual references | 27,375 | 19,359 | 17,768 | 23,530 | +1,591 | -4,171 | 5,088 |
| Crash checks | 1,682 | 1,682 | 1,682 | 1,639 | +0 | +43 | 0 |

## Change from the archived control runs

| Browser | Group | Archived | Fresh | Gained | Lost | Fresh timeouts | Other errors |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Blood | Functional files | 14,883 | 14,866 | 2 | 19 | 585 | 632 |
| Blood | Visual references | 17,768 | 17,768 | 0 | 0 | 0 | 0 |
| Blood | Crash checks | 1,682 | 1,682 | 0 | 0 | 0 | 0 |
| Chrome | Functional files | 18,710 | 18,723 | 33 | 20 | 141 | 27 |
| Chrome | Visual references | 23,543 | 23,530 | 3 | 16 | 15 | 16 |
| Chrome | Crash checks | 1,641 | 1,639 | 1 | 3 | 10 | 33 |

## Method

Every group uses the same file inventory, browser binaries, viewport, server certificates and deadlines as the archived control for that group. Each functional file needs a completed harness and all reported subtests passing. Crash checks measure completion within the budget. A timeout or a stopped process can fail one.

The first Chrome crash run stopped after 876 rows with resource errors. It was kept for diagnosis. The complete rerun uses fresh browser processes in deterministic batches. A batch that loses its browser retains all recorded outcomes, including failures, and resumes with the unrun IDs. The complete run resumed after 1,536 crash checks and 20,159 visual references. No failed ID gets a replacement score. The [runner instructions](../../../tests/wpt/README.md) describe the order and batch sizes.

A Chrome pass missed by Crowser is a file that passed in Chrome and failed in Crowser. Files where only Crowser passed do not reduce that count. Differences between reruns include timeout and scheduling variation.

[All paired results (CSV, gzip)](recheck.csv.gz) · [Release summary with pinned hashes](summary.json)
