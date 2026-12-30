# Paired interaction timings for 0.3.1 and 0.3.2-dev.89

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1 ms | 0.3.2-dev.89 ms | Ratio and result for 0.3.2-dev.89 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.997 | 18.113 | 0.828 (0.768–0.899) · slower |
| Parse and lay out a 1,000-row template | 12.573 | 14.041 | 0.895 (0.801–0.942) · slower |
| Update 100 of 1,000 live rows | 3.134 | 3.493 | 0.897 (0.795–1.118) · unclear |
| Select and read 500 matching rows | 1.543 | 1.382 | 1.116 (0.909–1.301) · unclear |
| Dispatch 1,000 bubbling events | 8.109 | 8.608 | 0.942 (0.865–1.077) · unclear |
| Restyle and measure 1,000 rows | 3.597 | 3.401 | 1.058 (0.883–1.173) · unclear |
| Parse and aggregate 10,000 objects | 11.713 | 9.203 | 1.273 (1.104–1.504) · faster |
| Build, filter and sort 10,000 records | 21.330 | 21.437 | 0.995 (0.922–1.061) · unclear |
| Repaint and capture 300 tiles | 7.576 | 8.100 | 0.935 (0.818–1.099) · unclear |

The newer build was faster on 1 of 9 operations and slower on 2. The other 6 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions-0.3.1.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
