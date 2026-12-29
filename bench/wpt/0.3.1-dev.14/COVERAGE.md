# Reference coverage in Crowser 0.3.1-dev.14

A miss means that the reference passed a file and Crowser did not. The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score without closing a miss on another file.

Changes use [0.3.1-dev.13](../0.3.1-dev.13/RECHECK.md) and the same [control outcomes](RECHECK.md) on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. Unchanged scores can include both.

| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | Blood | 14,866 | 13,322 | 3,283 | 1,582 | 41 | 3 | 1,544 |
| Functional files | Chrome | 18,723 | 15,575 | 1,030 | 3,201 | 60 | 7 | 3,148 |
| Functional files | Either | 19,606 | 16,168 | 437 | 3,497 | 67 | 8 | 3,438 |
| Visual references | Blood | 17,768 | 15,310 | 4,069 | 2,463 | 5 | 0 | 2,458 |
| Visual references | Chrome | 23,530 | 18,456 | 923 | 5,080 | 6 | 0 | 5,074 |
| Visual references | Either | 23,946 | 18,694 | 685 | 5,258 | 6 | 0 | 5,252 |
| Crash checks | Blood | 1,682 | 1,680 | 0 | 0 | 0 | 2 | 2 |
| Crash checks | Chrome | 1,639 | 1,637 | 43 | 0 | 0 | 2 | 2 |
| Crash checks | Either | 1,682 | 1,680 | 0 | 0 | 0 | 2 | 2 |

Each browser runs separately. The report retains the full run's timeouts, errors and plain white visual passes. Passing a file in two browsers does not prove that all subtests were identical. A crash check only requires completion within the budget. See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).
