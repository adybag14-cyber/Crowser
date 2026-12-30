# Second interaction trial for Crowser 0.3.2-dev.39

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.403 | 9.268 | 16.157 | 0.533 (0.493–0.603) · slower | 0.928 (0.871–0.983) · slower |
| Parse and lay out a 1,000-row template | 12.400 | 7.393 | 16.301 | 0.596 (0.560–0.641) · slower | 1.315 (1.268–1.380) · faster |
| Update 100 of 1,000 live rows | 3.555 | 3.818 | 5.472 | 1.074 (0.925–1.222) · unclear | 1.539 (1.421–1.762) · faster |
| Select and read 500 matching rows | 1.566 | 1.847 | 2.501 | 1.180 (1.046–1.330) · faster | 1.597 (1.410–1.834) · faster |
| Dispatch 1,000 bubbling events | 8.892 | 7.566 | 5.501 | 0.851 (0.715–0.993) · slower | 0.619 (0.531–0.721) · slower |
| Restyle and measure 1,000 rows | 3.624 | 3.509 | 10.247 | 0.968 (0.812–1.077) · unclear | 2.827 (2.540–3.112) · faster |
| Parse and aggregate 10,000 objects | 8.988 | 16.170 | 4.353 | 1.799 (1.555–1.946) · faster | 0.484 (0.406–0.547) · slower |
| Build, filter and sort 10,000 records | 18.193 | 24.570 | 5.119 | 1.350 (1.252–1.421) · faster | 0.281 (0.261–0.331) · slower |
| Repaint and capture 300 tiles | 7.539 | 8.390 | 46.283 | 1.113 (0.925–1.267) · unclear | 6.139 (5.529–6.629) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 4 | 2 | 3 |
| Blood | 48 | 3 | 3 | 3 |
| Chrome | 24 | 5 | 3 | 1 |
| Chrome | 48 | 5 | 4 | 0 |

Crowser was faster than Blood in both trials on the following interactions.

- Select and read 500 matching rows
- Parse and aggregate 10,000 objects
- Build, filter and sort 10,000 records

Crowser was faster than Chrome in both trials on the following interactions.

- Parse and lay out a 1,000-row template
- Update 100 of 1,000 live rows
- Select and read 500 matching rows
- Restyle and measure 1,000 rows
- Repaint and capture 300 tiles

The two runs share one host and test inputs. No samples were pooled. An inconclusive interval cannot establish equal speed. [Raw repeat](repeat-interactions.json) · [Lab method](../README.md)
