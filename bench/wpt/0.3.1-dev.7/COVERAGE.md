# Reference coverage in Crowser 0.3.1-dev.7

A miss means that the reference passed a file and Crowser did not. The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score without closing a miss on another file.

Changes use [0.3.1-dev.6](../0.3.1-dev.6/RECHECK.md) and the same [control outcomes](RECHECK.md) on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. Unchanged scores can include both.

| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | Blood | 14,866 | 13,252 | 3,267 | 1,616 | 4 | 2 | 1,614 |
| Functional files | Chrome | 18,723 | 15,498 | 1,021 | 3,231 | 10 | 4 | 3,225 |
| Functional files | Either | 19,606 | 16,084 | 435 | 3,528 | 10 | 4 | 3,522 |
| Visual references | Blood | 17,768 | 15,297 | 4,052 | 2,489 | 18 | 0 | 2,471 |
| Visual references | Chrome | 23,530 | 18,435 | 914 | 5,113 | 18 | 0 | 5,095 |
| Visual references | Either | 23,946 | 18,672 | 677 | 5,292 | 18 | 0 | 5,274 |
| Crash checks | Blood | 1,682 | 1,682 | 0 | 0 | 0 | 0 | 0 |
| Crash checks | Chrome | 1,639 | 1,639 | 43 | 0 | 0 | 0 | 0 |
| Crash checks | Either | 1,682 | 1,682 | 0 | 0 | 0 | 0 | 0 |

Each browser runs separately. The report retains the full run's timeouts, errors and plain white visual passes. Passing a file in two browsers does not prove that all subtests were identical. A crash check only requires completion within the budget. See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).
