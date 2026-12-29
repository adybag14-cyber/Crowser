# Paired interaction timings for 0.3.1 and 0.3.2-dev.4

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1 ms | 0.3.2-dev.4 ms | Ratio and result for 0.3.2-dev.4 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 13.625 | 13.947 | 0.977 (0.916–1.024) · unclear |
| Parse and lay out a 1,000-row template | 10.911 | 10.767 | 1.013 (0.920–1.149) · unclear |
| Update 100 of 1,000 live rows | 2.986 | 2.788 | 1.071 (0.894–1.216) · unclear |
| Select and read 500 matching rows | 1.489 | 1.549 | 0.961 (0.871–1.077) · unclear |
| Dispatch 1,000 bubbling events | 8.423 | 8.902 | 0.946 (0.772–1.202) · unclear |
| Restyle and measure 1,000 rows | 3.546 | 3.498 | 1.014 (0.808–1.178) · unclear |
| Parse and aggregate 10,000 objects | 11.956 | 13.476 | 0.887 (0.843–0.956) · slower |
| Build, filter and sort 10,000 records | 19.756 | 19.866 | 0.994 (0.900–1.098) · unclear |
| Repaint and capture 300 tiles | 8.536 | 8.262 | 1.033 (0.880–1.270) · unclear |

The newer build was faster on 0 of 9 operations and slower on 1. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
