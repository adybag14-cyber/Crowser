# Paired interaction timings for 0.3.1-dev.5 and 0.3.1-dev.6

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.5 ms | 0.3.1-dev.6 ms | Ratio and result for 0.3.1-dev.6 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 25.452 | 25.337 | 1.005 (0.965–1.048) · unclear |
| Parse and lay out a 1,000-row template | 17.148 | 15.302 | 1.121 (1.004–1.224) · faster |
| Update 100 of 1,000 live rows | 4.552 | 4.279 | 1.064 (0.962–1.155) · unclear |
| Select and read 500 matching rows | 1.879 | 1.820 | 1.032 (0.979–1.195) · unclear |
| Dispatch 1,000 bubbling events | 7.201 | 7.518 | 0.958 (0.761–1.197) · unclear |
| Restyle and measure 1,000 rows | 3.750 | 4.177 | 0.898 (0.761–1.109) · unclear |
| Parse and aggregate 10,000 objects | 12.001 | 11.095 | 1.082 (0.950–1.153) · unclear |
| Build, filter and sort 10,000 records | 19.826 | 21.042 | 0.942 (0.894–1.056) · unclear |
| Repaint and capture 300 tiles | 8.266 | 7.829 | 1.056 (0.958–1.189) · unclear |

The newer build was faster on 1 of 9 operations and slower on 0. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
