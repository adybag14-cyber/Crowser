# Paired interaction timings for 0.3.3 and 0.3.4

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.3 ms | 0.3.4 ms | Ratio and result for 0.3.4 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 12.763 | 9.489 | 1.345 (1.231–1.459) · faster |
| Parse and lay out a 1,000-row template | 7.329 | 4.478 | 1.636 (1.478–1.832) · faster |
| Update 100 of 1,000 live rows | 2.569 | 1.751 | 1.467 (1.189–1.799) · faster |
| Select and read 500 matching rows | 1.493 | 1.456 | 1.025 (0.834–1.256) · unclear |
| Dispatch 1,000 bubbling events | 6.766 | 7.140 | 0.948 (0.808–1.248) · unclear |
| Restyle and measure 1,000 rows | 3.027 | 2.710 | 1.117 (0.847–1.299) · unclear |
| Parse and aggregate 10,000 objects | 4.667 | 4.633 | 1.007 (0.863–1.275) · unclear |
| Build, filter and sort 10,000 records | 5.557 | 5.290 | 1.050 (0.870–1.219) · unclear |
| Repaint and capture 300 tiles | 7.442 | 7.589 | 0.981 (0.879–1.094) · unclear |

The newer build was faster on 3 of 9 operations and slower on 0. The other 6 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
