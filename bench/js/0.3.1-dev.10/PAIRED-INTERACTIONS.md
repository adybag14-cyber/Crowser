# Paired interaction timings for 0.3.1-dev.9 and 0.3.1-dev.10

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.9 ms | 0.3.1-dev.10 ms | Ratio and result for 0.3.1-dev.10 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 18.046 | 17.880 | 1.009 (0.916–1.046) · unclear |
| Parse and lay out a 1,000-row template | 13.808 | 13.792 | 1.001 (0.949–1.076) · unclear |
| Update 100 of 1,000 live rows | 3.820 | 2.768 | 1.380 (1.100–1.632) · faster |
| Select and read 500 matching rows | 1.672 | 1.509 | 1.108 (0.948–1.272) · unclear |
| Dispatch 1,000 bubbling events | 7.512 | 8.199 | 0.916 (0.780–1.103) · unclear |
| Restyle and measure 1,000 rows | 4.327 | 4.399 | 0.984 (0.789–1.265) · unclear |
| Parse and aggregate 10,000 objects | 11.397 | 12.216 | 0.933 (0.866–1.071) · unclear |
| Build, filter and sort 10,000 records | 34.787 | 17.649 | 1.971 (1.784–2.072) · faster |
| Repaint and capture 300 tiles | 8.224 | 7.884 | 1.043 (0.923–1.160) · unclear |

The newer build was faster on 2 of 9 operations and slower on 0. The other 7 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
