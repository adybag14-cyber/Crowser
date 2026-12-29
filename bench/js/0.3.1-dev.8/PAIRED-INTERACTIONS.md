# Paired interaction timings for 0.3.1-dev.7 and 0.3.1-dev.8

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.7 ms | 0.3.1-dev.8 ms | Ratio and result for 0.3.1-dev.8 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 19.186 | 18.589 | 1.032 (0.941–1.135) · unclear |
| Parse and lay out a 1,000-row template | 14.269 | 14.227 | 1.003 (0.937–1.061) · unclear |
| Update 100 of 1,000 live rows | 4.028 | 3.862 | 1.043 (0.887–1.290) · unclear |
| Select and read 500 matching rows | 1.973 | 1.743 | 1.132 (0.981–1.268) · unclear |
| Dispatch 1,000 bubbling events | 9.640 | 9.144 | 1.054 (0.888–1.138) · unclear |
| Restyle and measure 1,000 rows | 3.579 | 3.365 | 1.064 (0.869–1.361) · unclear |
| Parse and aggregate 10,000 objects | 11.998 | 10.847 | 1.106 (0.973–1.291) · unclear |
| Build, filter and sort 10,000 records | 19.004 | 18.395 | 1.033 (0.955–1.118) · unclear |
| Repaint and capture 300 tiles | 8.175 | 8.005 | 1.021 (0.894–1.197) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
