# Paired interaction timings for 0.3.2-dev.60 and 0.3.2-dev.79

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.60 ms | 0.3.2-dev.79 ms | Ratio and result for 0.3.2-dev.79 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 18.809 | 18.543 | 1.014 (0.937–1.082) · unclear |
| Parse and lay out a 1,000-row template | 11.894 | 11.695 | 1.017 (0.899–1.080) · unclear |
| Update 100 of 1,000 live rows | 2.855 | 2.912 | 0.980 (0.724–1.179) · unclear |
| Select and read 500 matching rows | 1.491 | 1.485 | 1.004 (0.881–1.127) · unclear |
| Dispatch 1,000 bubbling events | 11.422 | 11.935 | 0.957 (0.860–1.079) · unclear |
| Restyle and measure 1,000 rows | 5.074 | 5.014 | 1.012 (0.902–1.097) · unclear |
| Parse and aggregate 10,000 objects | 12.659 | 12.366 | 1.024 (0.950–1.101) · unclear |
| Build, filter and sort 10,000 records | 26.420 | 25.562 | 1.034 (0.979–1.118) · unclear |
| Repaint and capture 300 tiles | 10.020 | 9.940 | 1.008 (0.922–1.076) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
