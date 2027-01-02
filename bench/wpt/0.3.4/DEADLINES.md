# Test262 deadline check

Nine Test262 URLs that passed in the 0.3.3 report reached the 13-second page deadline in 0.3.4. They were two URI decoding cases and seven parts of the date offset caching test. We checked both URI cases and all eight date parts again with one worker per run and the same deadline. None of these runs replaces a score in the full WPT report.

The first two columns use the archived full runs. The last two compare fresh Linux native builds from the release timing study on this machine. Times are per page including launch. A deadline may also reflect differences in system load.

| Test262 page | 0.3.3 full | 0.3.4 full | 0.3.3 single | 0.3.4 single |
| --- | --- | --- | --- | --- |
| built-ins/decodeURI/S15.1.3.1_A2.5_T1.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (10.55 s) | PASS (10.85 s) |
| built-ins/decodeURIComponent/S15.1.3.2_A2.5_T1.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (10.32 s) | PASS (10.80 s) |
| staging/sm/Date/dst-offset-caching-1-of-8.test262.html | PASS | PASS 10.61 s | PASS (4.46 s) | PASS (5.05 s) |
| staging/sm/Date/dst-offset-caching-2-of-8.test262.html | PASS | ERROR (deadline) 13.03 s | PASS (6.15 s) | PASS (7.05 s) |
| staging/sm/Date/dst-offset-caching-3-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (5.58 s) | PASS (5.88 s) |
| staging/sm/Date/dst-offset-caching-4-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (6.12 s) | PASS (5.87 s) |
| staging/sm/Date/dst-offset-caching-5-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (5.79 s) | PASS (5.46 s) |
| staging/sm/Date/dst-offset-caching-6-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (6.20 s) | PASS (6.10 s) |
| staging/sm/Date/dst-offset-caching-7-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (5.50 s) | PASS (6.47 s) |
| staging/sm/Date/dst-offset-caching-8-of-8.test262.html | PASS | ERROR (deadline) 13.02 s | PASS (4.94 s) | PASS (6.53 s) |

[One-worker data](deadlines.json) · [Full URL changes](CHANGES.md) · [Verifier](../../../tests/wpt/deadline_check.py)
