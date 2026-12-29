# Paired interaction timings for 0.3.1-dev.6 and 0.3.1-dev.7

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.6 ms | 0.3.1-dev.7 ms | Ratio and result for 0.3.1-dev.7 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 19.440 | 20.146 | 0.965 (0.902–1.055) · unclear |
| Parse and lay out a 1,000-row template | 16.068 | 16.026 | 1.003 (0.936–1.087) · unclear |
| Update 100 of 1,000 live rows | 4.753 | 4.635 | 1.025 (0.915–1.234) · unclear |
| Select and read 500 matching rows | 2.063 | 2.020 | 1.021 (0.881–1.132) · unclear |
| Dispatch 1,000 bubbling events | 7.854 | 8.135 | 0.965 (0.800–1.145) · unclear |
| Restyle and measure 1,000 rows | 3.795 | 3.792 | 1.001 (0.807–1.272) · unclear |
| Parse and aggregate 10,000 objects | 11.968 | 11.251 | 1.064 (0.947–1.174) · unclear |
| Build, filter and sort 10,000 records | 16.518 | 16.798 | 0.983 (0.906–1.051) · unclear |
| Repaint and capture 300 tiles | 8.937 | 8.294 | 1.077 (0.984–1.233) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
