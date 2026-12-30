# Second interaction trial for Crowser 0.3.2-dev.28

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.597 | 9.229 | 16.139 | 0.556 (0.485–0.624) · slower | 0.972 (0.882–1.050) · unclear |
| Parse and lay out a 1,000-row template | 11.766 | 7.425 | 16.097 | 0.631 (0.536–0.694) · slower | 1.368 (1.269–1.496) · faster |
| Update 100 of 1,000 live rows | 3.038 | 3.218 | 5.302 | 1.059 (0.958–1.205) · unclear | 1.745 (1.556–2.082) · faster |
| Select and read 500 matching rows | 1.606 | 1.800 | 2.531 | 1.121 (0.961–1.248) · unclear | 1.576 (1.325–1.824) · faster |
| Dispatch 1,000 bubbling events | 10.096 | 8.321 | 6.258 | 0.824 (0.759–0.889) · slower | 0.620 (0.570–0.681) · slower |
| Restyle and measure 1,000 rows | 5.028 | 3.315 | 11.663 | 0.659 (0.619–0.785) · slower | 2.319 (2.173–2.703) · faster |
| Parse and aggregate 10,000 objects | 10.327 | 19.617 | 5.598 | 1.900 (1.773–2.023) · faster | 0.542 (0.469–0.593) · slower |
| Build, filter and sort 10,000 records | 17.325 | 22.054 | 5.699 | 1.273 (1.194–1.330) · faster | 0.329 (0.296–0.357) · slower |
| Repaint and capture 300 tiles | 9.432 | 9.768 | 43.740 | 1.036 (0.950–1.110) · unclear | 4.637 (4.103–4.943) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 2 | 4 | 3 |
| Chrome | 24 | 5 | 3 | 1 |
| Chrome | 48 | 5 | 3 | 1 |

Crowser was faster than Blood in both trials on the following interactions.

- Parse and aggregate 10,000 objects
- Build, filter and sort 10,000 records

Crowser was faster than Chrome in both trials on the following interactions.

- Parse and lay out a 1,000-row template
- Update 100 of 1,000 live rows
- Select and read 500 matching rows
- Restyle and measure 1,000 rows
- Repaint and capture 300 tiles

The two runs share one host and test inputs. No samples were pooled. An inconclusive interval cannot establish equal speed. [Raw repeat](repeat-interactions.json) · [Lab method](../README.md)
