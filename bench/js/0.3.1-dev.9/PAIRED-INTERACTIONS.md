# Paired interaction timings for 0.3.1-dev.8 and 0.3.1-dev.9

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.8 ms | 0.3.1-dev.9 ms | Ratio and result for 0.3.1-dev.9 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 18.844 | 19.243 | 0.979 (0.925–1.090) · unclear |
| Parse and lay out a 1,000-row template | 15.782 | 15.303 | 1.031 (0.973–1.104) · unclear |
| Update 100 of 1,000 live rows | 3.745 | 3.288 | 1.139 (0.951–1.307) · unclear |
| Select and read 500 matching rows | 1.513 | 1.587 | 0.954 (0.826–1.068) · unclear |
| Dispatch 1,000 bubbling events | 7.595 | 7.993 | 0.950 (0.805–1.116) · unclear |
| Restyle and measure 1,000 rows | 4.137 | 4.045 | 1.023 (0.782–1.280) · unclear |
| Parse and aggregate 10,000 objects | 10.834 | 10.821 | 1.001 (0.805–1.199) · unclear |
| Build, filter and sort 10,000 records | 19.618 | 36.468 | 0.538 (0.496–0.589) · slower |
| Repaint and capture 300 tiles | 8.220 | 8.131 | 1.011 (0.895–1.124) · unclear |

The newer build was faster on 0 of 9 operations and slower on 1. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
