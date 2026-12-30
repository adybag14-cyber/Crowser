# Paired interaction timings for 0.3.2-dev.18 and 0.3.2-dev.28

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.18 ms | 0.3.2-dev.28 ms | Ratio and result for 0.3.2-dev.28 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 16.859 | 18.049 | 0.934 (0.873–1.064) · unclear |
| Parse and lay out a 1,000-row template | 11.430 | 10.464 | 1.092 (0.945–1.157) · unclear |
| Update 100 of 1,000 live rows | 2.537 | 3.149 | 0.806 (0.671–0.956) · slower |
| Select and read 500 matching rows | 1.486 | 1.411 | 1.053 (0.930–1.267) · unclear |
| Dispatch 1,000 bubbling events | 8.145 | 7.719 | 1.055 (0.887–1.229) · unclear |
| Restyle and measure 1,000 rows | 3.640 | 3.578 | 1.017 (0.834–1.186) · unclear |
| Parse and aggregate 10,000 objects | 9.868 | 9.720 | 1.015 (0.907–1.146) · unclear |
| Build, filter and sort 10,000 records | 22.129 | 21.373 | 1.035 (0.951–1.149) · unclear |
| Repaint and capture 300 tiles | 7.755 | 7.392 | 1.049 (0.871–1.178) · unclear |

The newer build was faster on 0 of 9 operations and slower on 1. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
