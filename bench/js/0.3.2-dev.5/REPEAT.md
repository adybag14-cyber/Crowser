# Second interaction trial for Crowser 0.3.2-dev.5

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 15.654 | 9.108 | 15.251 | 0.582 (0.528–0.648) · slower | 0.974 (0.916–1.045) · unclear |
| Parse and lay out a 1,000-row template | 12.401 | 8.160 | 16.915 | 0.658 (0.605–0.741) · slower | 1.364 (1.315–1.463) · faster |
| Update 100 of 1,000 live rows | 3.089 | 3.243 | 4.922 | 1.050 (0.898–1.182) · unclear | 1.593 (1.448–1.853) · faster |
| Select and read 500 matching rows | 1.702 | 1.921 | 2.468 | 1.129 (0.974–1.191) · unclear | 1.450 (1.237–1.585) · faster |
| Dispatch 1,000 bubbling events | 7.743 | 5.762 | 5.081 | 0.744 (0.643–0.920) · slower | 0.656 (0.575–0.807) · slower |
| Restyle and measure 1,000 rows | 4.267 | 3.471 | 10.373 | 0.814 (0.661–0.980) · slower | 2.431 (2.186–2.946) · faster |
| Parse and aggregate 10,000 objects | 9.581 | 16.926 | 5.009 | 1.767 (1.552–2.028) · faster | 0.523 (0.448–0.621) · slower |
| Build, filter and sort 10,000 records | 18.169 | 22.145 | 5.855 | 1.219 (1.142–1.363) · faster | 0.322 (0.282–0.362) · slower |
| Repaint and capture 300 tiles | 9.300 | 9.657 | 43.191 | 1.038 (0.901–1.186) · unclear | 4.644 (4.317–5.441) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 3 | 2 | 4 |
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
