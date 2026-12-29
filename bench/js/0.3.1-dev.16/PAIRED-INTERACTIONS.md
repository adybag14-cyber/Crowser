# Paired interaction timings for 0.3.1-dev.14 and 0.3.1-dev.16

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.14 ms | 0.3.1-dev.16 ms | Ratio and result for 0.3.1-dev.16 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 16.921 | 15.429 | 1.097 (1.019–1.159) · faster |
| Parse and lay out a 1,000-row template | 11.980 | 10.760 | 1.113 (0.926–1.213) · unclear |
| Update 100 of 1,000 live rows | 2.824 | 3.140 | 0.899 (0.802–1.086) · unclear |
| Select and read 500 matching rows | 1.709 | 1.495 | 1.144 (0.884–1.298) · unclear |
| Dispatch 1,000 bubbling events | 9.284 | 9.102 | 1.020 (0.897–1.135) · unclear |
| Restyle and measure 1,000 rows | 4.625 | 4.422 | 1.046 (0.888–1.267) · unclear |
| Parse and aggregate 10,000 objects | 14.118 | 13.603 | 1.038 (0.958–1.208) · unclear |
| Build, filter and sort 10,000 records | 18.114 | 18.216 | 0.994 (0.916–1.099) · unclear |
| Repaint and capture 300 tiles | 9.125 | 9.284 | 0.983 (0.844–1.092) · unclear |

The newer build was faster on 1 of 9 operations and slower on 0. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
