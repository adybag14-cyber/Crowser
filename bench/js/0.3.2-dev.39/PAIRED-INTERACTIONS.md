# Paired interaction timings for 0.3.2-dev.28 and 0.3.2-dev.39

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.28 ms | 0.3.2-dev.39 ms | Ratio and result for 0.3.2-dev.39 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.508 | 14.775 | 0.982 (0.896–1.086) · unclear |
| Parse and lay out a 1,000-row template | 10.874 | 10.477 | 1.038 (0.926–1.090) · unclear |
| Update 100 of 1,000 live rows | 2.881 | 2.704 | 1.065 (0.920–1.360) · unclear |
| Select and read 500 matching rows | 1.364 | 1.360 | 1.003 (0.875–1.142) · unclear |
| Dispatch 1,000 bubbling events | 8.723 | 9.545 | 0.914 (0.824–1.042) · unclear |
| Restyle and measure 1,000 rows | 3.510 | 3.883 | 0.904 (0.762–1.035) · unclear |
| Parse and aggregate 10,000 objects | 8.971 | 9.266 | 0.968 (0.869–1.100) · unclear |
| Build, filter and sort 10,000 records | 18.458 | 17.338 | 1.065 (0.973–1.125) · unclear |
| Repaint and capture 300 tiles | 9.200 | 9.274 | 0.992 (0.907–1.108) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
