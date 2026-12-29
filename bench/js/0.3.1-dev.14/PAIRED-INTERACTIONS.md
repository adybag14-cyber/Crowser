# Paired interaction timings for 0.3.1-dev.13 and 0.3.1-dev.14

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.13 ms | 0.3.1-dev.14 ms | Ratio and result for 0.3.1-dev.14 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 16.134 | 15.898 | 1.015 (0.947–1.086) · unclear |
| Parse and lay out a 1,000-row template | 11.820 | 11.250 | 1.051 (0.956–1.120) · unclear |
| Update 100 of 1,000 live rows | 2.875 | 3.248 | 0.885 (0.793–1.026) · unclear |
| Select and read 500 matching rows | 1.443 | 1.508 | 0.957 (0.804–1.092) · unclear |
| Dispatch 1,000 bubbling events | 6.898 | 8.074 | 0.854 (0.715–1.086) · unclear |
| Restyle and measure 1,000 rows | 4.145 | 4.345 | 0.954 (0.744–1.139) · unclear |
| Parse and aggregate 10,000 objects | 11.962 | 12.490 | 0.958 (0.826–1.081) · unclear |
| Build, filter and sort 10,000 records | 22.424 | 21.528 | 1.042 (0.953–1.135) · unclear |
| Repaint and capture 300 tiles | 8.014 | 7.920 | 1.012 (0.924–1.132) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
