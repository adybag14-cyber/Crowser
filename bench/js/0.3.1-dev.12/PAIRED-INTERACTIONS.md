# Paired interaction timings for 0.3.1-dev.11 and 0.3.1-dev.12

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.1-dev.11 ms | 0.3.1-dev.12 ms | Ratio and result for 0.3.1-dev.12 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 17.123 | 17.321 | 0.989 (0.914–1.072) · unclear |
| Parse and lay out a 1,000-row template | 13.046 | 12.777 | 1.021 (0.924–1.091) · unclear |
| Update 100 of 1,000 live rows | 2.765 | 3.086 | 0.896 (0.786–1.004) · unclear |
| Select and read 500 matching rows | 1.502 | 1.321 | 1.137 (0.992–1.336) · unclear |
| Dispatch 1,000 bubbling events | 8.828 | 8.652 | 1.020 (0.957–1.110) · unclear |
| Restyle and measure 1,000 rows | 5.057 | 4.974 | 1.017 (0.894–1.117) · unclear |
| Parse and aggregate 10,000 objects | 12.086 | 11.178 | 1.081 (0.879–1.190) · unclear |
| Build, filter and sort 10,000 records | 16.478 | 18.096 | 0.911 (0.855–1.010) · unclear |
| Repaint and capture 300 tiles | 8.255 | 7.937 | 1.040 (0.914–1.155) · unclear |

The newer build was faster on 0 of 9 operations and slower on 0. The other 9 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
