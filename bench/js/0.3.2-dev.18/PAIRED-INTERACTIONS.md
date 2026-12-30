# Paired interaction timings for 0.3.2-dev.5 and 0.3.2-dev.18

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.5 ms | 0.3.2-dev.18 ms | Ratio and result for 0.3.2-dev.18 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.721 | 15.141 | 0.972 (0.868–1.072) · unclear |
| Parse and lay out a 1,000-row template | 11.467 | 11.788 | 0.973 (0.886–1.076) · unclear |
| Update 100 of 1,000 live rows | 3.603 | 3.633 | 0.992 (0.892–1.127) · unclear |
| Select and read 500 matching rows | 1.603 | 1.552 | 1.033 (0.825–1.197) · unclear |
| Dispatch 1,000 bubbling events | 7.262 | 8.184 | 0.887 (0.783–1.193) · unclear |
| Restyle and measure 1,000 rows | 3.615 | 3.132 | 1.154 (0.899–1.410) · unclear |
| Parse and aggregate 10,000 objects | 8.898 | 9.702 | 0.917 (0.762–1.098) · unclear |
| Build, filter and sort 10,000 records | 18.321 | 19.172 | 0.956 (0.885–1.064) · unclear |
| Repaint and capture 300 tiles | 8.870 | 8.521 | 1.041 (0.932–1.110) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
