# Paired interaction timings for 0.3.1-dev.10 and 0.3.1-dev.11

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.10 ms | 0.3.1-dev.11 ms | Ratio and result for 0.3.1-dev.11 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 17.484 | 15.930 | 1.098 (1.038–1.214) · faster |
| Parse and lay out a 1,000-row template | 13.894 | 11.011 | 1.262 (1.148–1.370) · faster |
| Update 100 of 1,000 live rows | 2.779 | 2.616 | 1.062 (0.916–1.335) · unclear |
| Select and read 500 matching rows | 1.506 | 1.650 | 0.912 (0.820–1.117) · unclear |
| Dispatch 1,000 bubbling events | 7.558 | 7.077 | 1.068 (0.942–1.358) · unclear |
| Restyle and measure 1,000 rows | 3.468 | 3.954 | 0.877 (0.767–1.120) · unclear |
| Parse and aggregate 10,000 objects | 12.529 | 12.994 | 0.964 (0.880–1.022) · unclear |
| Build, filter and sort 10,000 records | 17.349 | 17.121 | 1.013 (0.912–1.080) · unclear |
| Repaint and capture 300 tiles | 8.501 | 7.416 | 1.146 (0.982–1.252) · unclear |

The newer build was faster on 2 of 9 operations and slower on 0. The other 7 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
