# Paired interaction timings for 0.3.2-dev.49 and 0.3.2-dev.60

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.49 ms | 0.3.2-dev.60 ms | Ratio and result for 0.3.2-dev.60 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 18.420 | 17.919 | 1.028 (0.933–1.103) · unclear |
| Parse and lay out a 1,000-row template | 11.950 | 12.113 | 0.987 (0.925–1.073) · unclear |
| Update 100 of 1,000 live rows | 3.039 | 3.083 | 0.986 (0.877–1.146) · unclear |
| Select and read 500 matching rows | 1.626 | 1.658 | 0.981 (0.820–1.282) · unclear |
| Dispatch 1,000 bubbling events | 7.713 | 8.838 | 0.873 (0.779–1.047) · unclear |
| Restyle and measure 1,000 rows | 4.033 | 3.874 | 1.041 (0.904–1.222) · unclear |
| Parse and aggregate 10,000 objects | 10.095 | 9.833 | 1.027 (0.925–1.146) · unclear |
| Build, filter and sort 10,000 records | 22.114 | 24.351 | 0.908 (0.855–1.026) · unclear |
| Repaint and capture 300 tiles | 8.551 | 8.382 | 1.020 (0.880–1.106) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
