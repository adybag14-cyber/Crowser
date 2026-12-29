# Reference coverage in Crowser 0.3.1-dev.13

A miss means that the reference passed a file and Crowser did not. The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score without closing a miss on another file.

Changes use [0.3.1-dev.12](../0.3.1-dev.12/RECHECK.md) and the same [control outcomes](RECHECK.md) on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. Unchanged scores can include both.

| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | Blood | 14,866 | 13,284 | 3,259 | 1,584 | 6 | 4 | 1,582 |
| Functional files | Chrome | 18,723 | 15,522 | 1,021 | 3,191 | 9 | 19 | 3,201 |
| Functional files | Either | 19,606 | 16,109 | 434 | 3,486 | 9 | 20 | 3,497 |
| Visual references | Blood | 17,768 | 15,305 | 4,068 | 2,463 | 0 | 0 | 2,463 |
| Visual references | Chrome | 23,530 | 18,450 | 923 | 5,080 | 0 | 0 | 5,080 |
| Visual references | Either | 23,946 | 18,688 | 685 | 5,258 | 0 | 0 | 5,258 |
| Crash checks | Blood | 1,682 | 1,682 | 0 | 1 | 1 | 0 | 0 |
| Crash checks | Chrome | 1,639 | 1,639 | 43 | 1 | 1 | 0 | 0 |
| Crash checks | Either | 1,682 | 1,682 | 0 | 1 | 1 | 0 | 0 |

Each browser runs separately. The report retains the full run's timeouts, errors and plain white visual passes. Passing a file in two browsers does not prove that all subtests were identical. A crash check only requires completion within the budget. See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).
