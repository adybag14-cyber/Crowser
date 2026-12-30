# Paired interaction timings for 0.3.2-dev.39 and 0.3.2-dev.43

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.39 ms | 0.3.2-dev.43 ms | Ratio and result for 0.3.2-dev.43 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.611 | 14.265 | 1.024 (0.950–1.088) · unclear |
| Parse and lay out a 1,000-row template | 10.767 | 11.053 | 0.974 (0.859–1.077) · unclear |
| Update 100 of 1,000 live rows | 2.906 | 2.895 | 1.004 (0.870–1.255) · unclear |
| Select and read 500 matching rows | 1.411 | 1.456 | 0.969 (0.870–1.161) · unclear |
| Dispatch 1,000 bubbling events | 10.274 | 10.416 | 0.986 (0.919–1.106) · unclear |
| Restyle and measure 1,000 rows | 3.667 | 3.457 | 1.061 (0.941–1.282) · unclear |
| Parse and aggregate 10,000 objects | 8.905 | 9.116 | 0.977 (0.829–1.068) · unclear |
| Build, filter and sort 10,000 records | 17.274 | 19.076 | 0.906 (0.848–0.969) · slower |
| Repaint and capture 300 tiles | 8.598 | 6.793 | 1.266 (1.096–1.384) · faster |

The newer build was faster on 1 of 9 operations and slower on 1. The other 7 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
