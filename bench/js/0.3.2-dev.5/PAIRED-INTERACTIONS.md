# Paired interaction timings for 0.3.2-dev.4 and 0.3.2-dev.5

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.2-dev.4 ms | 0.3.2-dev.5 ms | Ratio and result for 0.3.2-dev.5 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 14.824 | 15.562 | 0.953 (0.890–1.009) · unclear |
| Parse and lay out a 1,000-row template | 10.765 | 10.904 | 0.987 (0.893–1.105) · unclear |
| Update 100 of 1,000 live rows | 2.768 | 2.946 | 0.940 (0.777–1.062) · unclear |
| Select and read 500 matching rows | 1.775 | 1.544 | 1.150 (0.884–1.450) · unclear |
| Dispatch 1,000 bubbling events | 7.134 | 7.770 | 0.918 (0.772–1.031) · unclear |
| Restyle and measure 1,000 rows | 3.392 | 3.244 | 1.046 (0.933–1.159) · unclear |
| Parse and aggregate 10,000 objects | 12.064 | 10.007 | 1.206 (1.092–1.321) · faster |
| Build, filter and sort 10,000 records | 17.944 | 18.254 | 0.983 (0.898–1.087) · unclear |
| Repaint and capture 300 tiles | 7.504 | 7.931 | 0.946 (0.814–1.088) · unclear |

The newer build was faster on 1 of 9 operations and slower on 0. The other 8 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
