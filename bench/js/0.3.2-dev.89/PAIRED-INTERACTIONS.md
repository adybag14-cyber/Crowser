# Paired interaction timings for 0.3.2-dev.79 and 0.3.2-dev.89

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.79 ms | 0.3.2-dev.89 ms | Ratio and result for 0.3.2-dev.89 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 19.664 | 17.592 | 1.118 (0.990–1.251) · unclear |
| Parse and lay out a 1,000-row template | 13.747 | 14.366 | 0.957 (0.920–1.016) · unclear |
| Update 100 of 1,000 live rows | 3.139 | 3.371 | 0.931 (0.781–1.162) · unclear |
| Select and read 500 matching rows | 1.489 | 1.242 | 1.199 (0.946–1.344) · unclear |
| Dispatch 1,000 bubbling events | 9.586 | 8.670 | 1.106 (0.903–1.205) · unclear |
| Restyle and measure 1,000 rows | 4.923 | 4.396 | 1.120 (0.898–1.353) · unclear |
| Parse and aggregate 10,000 objects | 9.571 | 9.199 | 1.040 (0.899–1.194) · unclear |
| Build, filter and sort 10,000 records | 22.127 | 20.857 | 1.061 (0.962–1.137) · unclear |
| Repaint and capture 300 tiles | 8.540 | 8.332 | 1.025 (0.948–1.138) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
