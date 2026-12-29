# Reference coverage in Crowser 0.3.1-dev.16

A miss means that the reference passed a file and Crowser did not. The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score without closing a miss on another file.

Changes use [0.3.1-dev.14](../0.3.1-dev.14/RECHECK.md) and the same [control outcomes](RECHECK.md) on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. Unchanged scores can include both.

| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | Blood | 14,866 | 13,340 | 3,288 | 1,544 | 23 | 5 | 1,526 |
| Functional files | Chrome | 18,723 | 15,598 | 1,030 | 3,148 | 28 | 5 | 3,125 |
| Functional files | Either | 19,606 | 16,191 | 437 | 3,438 | 29 | 6 | 3,415 |
| Visual references | Blood | 17,768 | 15,314 | 4,070 | 2,458 | 4 | 0 | 2,454 |
| Visual references | Chrome | 23,530 | 18,461 | 923 | 5,074 | 5 | 0 | 5,069 |
| Visual references | Either | 23,946 | 18,699 | 685 | 5,252 | 5 | 0 | 5,247 |
| Crash checks | Blood | 1,682 | 1,682 | 0 | 2 | 2 | 0 | 0 |
| Crash checks | Chrome | 1,639 | 1,639 | 43 | 2 | 2 | 0 | 0 |
| Crash checks | Either | 1,682 | 1,682 | 0 | 2 | 2 | 0 | 0 |

Each browser runs separately. The report retains the full run's timeouts, errors and plain white visual passes. Passing a file in two browsers does not prove that all subtests were identical. A crash check only requires completion within the budget. See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).
