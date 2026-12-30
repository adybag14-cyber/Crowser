# Paired interaction timings for 0.3.2-dev.60 and 0.3.2-dev.61

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.60 ms | 0.3.2-dev.61 ms | Ratio and result for 0.3.2-dev.61 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 15.870 | 12.524 | 1.267 (1.137–1.390) · faster |
| Parse and lay out a 1,000-row template | 11.941 | 10.113 | 1.181 (1.104–1.293) · faster |
| Update 100 of 1,000 live rows | 2.874 | 2.420 | 1.187 (1.028–1.359) · faster |
| Select and read 500 matching rows | 1.221 | 1.162 | 1.051 (0.881–1.257) · unclear |
| Dispatch 1,000 bubbling events | 8.581 | 6.376 | 1.346 (1.051–1.516) · faster |
| Restyle and measure 1,000 rows | 4.545 | 4.034 | 1.127 (1.009–1.271) · faster |
| Parse and aggregate 10,000 objects | 11.257 | 10.841 | 1.038 (0.945–1.099) · unclear |
| Build, filter and sort 10,000 records | 23.923 | 22.776 | 1.050 (0.993–1.131) · unclear |
| Repaint and capture 300 tiles | 8.451 | 9.801 | 0.862 (0.812–0.976) · slower |

The newer build was faster on 5 of 9 operations and slower on 1. The other 3 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
