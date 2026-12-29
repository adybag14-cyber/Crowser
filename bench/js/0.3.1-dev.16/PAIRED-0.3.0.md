# Paired interaction timings for 0.3.0 and 0.3.1-dev.16

Each operation used three warmups and 48 pairs. Both native binaries received the same inputs. Each four-round block starts with the older, newer, newer and older build in that order. The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.

| Interaction | 0.3.0 ms | 0.3.1-dev.16 ms | Ratio and result for 0.3.1-dev.16 |
| --- | ---: | ---: | --- |
| Create and lay out 1,000 rows | 36.523 | 16.103 | 2.268 (2.110–2.409) · faster |
| Parse and lay out a 1,000-row template | 27.775 | 11.816 | 2.351 (2.103–2.594) · faster |
| Update 100 of 1,000 live rows | 11.970 | 2.677 | 4.472 (3.714–5.007) · faster |
| Select and read 500 matching rows | 3.637 | 1.674 | 2.173 (1.915–2.439) · faster |
| Dispatch 1,000 bubbling events | 13.446 | 7.808 | 1.722 (1.594–2.093) · faster |
| Restyle and measure 1,000 rows | 18.094 | 3.781 | 4.785 (4.265–5.867) · faster |
| Parse and aggregate 10,000 objects | 42.324 | 12.923 | 3.275 (2.962–3.583) · faster |
| Build, filter and sort 10,000 records | 72.554 | 22.494 | 3.225 (2.949–3.497) · faster |
| Repaint and capture 300 tiles | 16.382 | 8.253 | 1.985 (1.702–2.429) · faster |

The newer build was faster on 9 of 9 operations and slower on 0. The other 0 comparisons were inconclusive.

The ratio divides the earlier build’s median by the newer build’s median. The intervals use 2,000 paired bootstrap draws at 95%. The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate [three-browser run](README.md).

[Raw pairs](paired-interactions-0.3.0.json) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)
