# Paired interaction timings for 0.3.1 and 0.3.2

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1 ms | 0.3.2 ms | Ratio and result for 0.3.2 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 15.779 | 18.280 | 0.863 (0.788–0.943) · slower |
| Parse and lay out a 1,000-row template | 13.457 | 15.012 | 0.896 (0.846–0.939) · slower |
| Update 100 of 1,000 live rows | 3.303 | 3.689 | 0.895 (0.782–0.982) · slower |
| Select and read 500 matching rows | 1.505 | 1.488 | 1.011 (0.899–1.105) · unclear |
| Dispatch 1,000 bubbling events | 6.412 | 7.513 | 0.853 (0.662–1.194) · unclear |
| Restyle and measure 1,000 rows | 3.948 | 4.098 | 0.963 (0.801–1.151) · unclear |
| Parse and aggregate 10,000 objects | 12.485 | 10.171 | 1.228 (1.109–1.366) · faster |
| Build, filter and sort 10,000 records | 22.907 | 21.930 | 1.045 (0.922–1.104) · unclear |
| Repaint and capture 300 tiles | 8.969 | 8.992 | 0.997 (0.891–1.108) · unclear |

The newer build was faster on 1 of 9 operations and slower on 3. The other 5 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
