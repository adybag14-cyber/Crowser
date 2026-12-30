# Paired interaction timings for 0.3.2-dev.43 and 0.3.2-dev.49

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.43 ms | 0.3.2-dev.49 ms | Ratio and result for 0.3.2-dev.49 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.446 | 15.942 | 0.906 (0.844–0.982) · slower |
| Parse and lay out a 1,000-row template | 10.826 | 11.737 | 0.922 (0.806–1.003) · unclear |
| Update 100 of 1,000 live rows | 2.740 | 3.021 | 0.907 (0.735–1.014) · unclear |
| Select and read 500 matching rows | 1.372 | 1.269 | 1.081 (0.945–1.239) · unclear |
| Dispatch 1,000 bubbling events | 7.973 | 7.324 | 1.089 (0.884–1.235) · unclear |
| Restyle and measure 1,000 rows | 3.696 | 3.756 | 0.984 (0.801–1.075) · unclear |
| Parse and aggregate 10,000 objects | 9.217 | 9.454 | 0.975 (0.842–1.079) · unclear |
| Build, filter and sort 10,000 records | 18.915 | 19.839 | 0.953 (0.895–1.010) · unclear |
| Repaint and capture 300 tiles | 7.781 | 6.943 | 1.121 (0.967–1.266) · unclear |

The newer build was faster on 0 of 9 operations and slower on 1. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
