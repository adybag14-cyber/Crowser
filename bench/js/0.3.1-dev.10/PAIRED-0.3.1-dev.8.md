# Paired interaction timings for 0.3.1-dev.8 and 0.3.1-dev.10

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.8 ms | 0.3.1-dev.10 ms | Ratio and result for 0.3.1-dev.10 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 20.020 | 19.744 | 1.014 (0.907–1.128) · unclear |
| Parse and lay out a 1,000-row template | 14.627 | 15.220 | 0.961 (0.875–1.040) · unclear |
| Update 100 of 1,000 live rows | 3.827 | 3.164 | 1.209 (0.953–1.635) · unclear |
| Select and read 500 matching rows | 1.768 | 1.762 | 1.004 (0.808–1.251) · unclear |
| Dispatch 1,000 bubbling events | 7.772 | 7.579 | 1.025 (0.875–1.177) · unclear |
| Restyle and measure 1,000 rows | 3.985 | 3.830 | 1.040 (0.932–1.266) · unclear |
| Parse and aggregate 10,000 objects | 11.025 | 12.794 | 0.862 (0.690–1.006) · unclear |
| Build, filter and sort 10,000 records | 19.571 | 18.922 | 1.034 (0.925–1.102) · unclear |
| Repaint and capture 300 tiles | 9.731 | 9.959 | 0.977 (0.872–1.058) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions-0.3.1-dev.8.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
