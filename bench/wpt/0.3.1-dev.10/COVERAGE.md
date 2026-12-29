# Reference coverage in Crowser 0.3.1-dev.10

A miss means that the reference passed a file and Crowser did not. The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score without closing a miss on another file.

Changes use [0.3.1-dev.9](../0.3.1-dev.9/RECHECK.md) and the same [control outcomes](RECHECK.md) on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. Unchanged scores can include both.

| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | Blood | 14,866 | 13,255 | 3,268 | 1,610 | 2 | 3 | 1,611 |
| Functional files | Chrome | 18,723 | 15,501 | 1,022 | 3,226 | 7 | 3 | 3,222 |
| Functional files | Either | 19,606 | 16,089 | 434 | 3,522 | 8 | 3 | 3,517 |
| Visual references | Blood | 17,768 | 15,299 | 4,056 | 2,471 | 3 | 1 | 2,469 |
| Visual references | Chrome | 23,530 | 18,438 | 917 | 5,169 | 78 | 1 | 5,092 |
| Visual references | Either | 23,946 | 18,676 | 679 | 5,348 | 79 | 1 | 5,270 |
| Crash checks | Blood | 1,682 | 1,682 | 0 | 0 | 0 | 0 | 0 |
| Crash checks | Chrome | 1,639 | 1,639 | 43 | 0 | 0 | 0 | 0 |
| Crash checks | Either | 1,682 | 1,682 | 0 | 0 | 0 | 0 | 0 |

Each browser runs separately. The report retains the full run's timeouts, errors and plain white visual passes. Passing a file in two browsers does not prove that all subtests were identical. A crash check only requires completion within the budget. See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).
