# Paired interaction timings for 0.3.1 and 0.3.2-dev.1

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1 ms | 0.3.2-dev.1 ms | Ratio and result for 0.3.2-dev.1 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 13.956 | 14.216 | 0.982 (0.895–1.109) · unclear |
| Parse and lay out a 1,000-row template | 11.496 | 10.545 | 1.090 (0.945–1.183) · unclear |
| Update 100 of 1,000 live rows | 2.840 | 2.533 | 1.121 (0.969–1.346) · unclear |
| Select and read 500 matching rows | 1.362 | 1.423 | 0.957 (0.800–1.088) · unclear |
| Dispatch 1,000 bubbling events | 7.157 | 6.838 | 1.047 (0.794–1.243) · unclear |
| Restyle and measure 1,000 rows | 3.572 | 3.760 | 0.950 (0.764–1.199) · unclear |
| Parse and aggregate 10,000 objects | 12.055 | 13.210 | 0.913 (0.824–0.986) · slower |
| Build, filter and sort 10,000 records | 17.351 | 17.527 | 0.990 (0.909–1.041) · unclear |
| Repaint and capture 300 tiles | 8.824 | 7.992 | 1.104 (0.949–1.180) · unclear |

The newer build was faster on 0 of 9 operations and slower on 1. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
