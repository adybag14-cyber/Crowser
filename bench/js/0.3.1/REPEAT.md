# Second interaction trial for Crowser 0.3.1

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.782 | 10.065 | 16.680 | 0.600 (0.548–0.651) · slower | 0.994 (0.930–1.076) · unclear |
| Parse and lay out a 1,000-row template | 12.205 | 6.866 | 16.866 | 0.563 (0.525–0.609) · slower | 1.382 (1.281–1.437) · faster |
| Update 100 of 1,000 live rows | 3.442 | 3.456 | 5.430 | 1.004 (0.832–1.051) · unclear | 1.578 (1.343–1.783) · faster |
| Select and read 500 matching rows | 1.725 | 1.760 | 2.494 | 1.020 (0.894–1.158) · unclear | 1.445 (1.336–1.711) · faster |
| Dispatch 1,000 bubbling events | 7.602 | 8.198 | 6.329 | 1.078 (1.002–1.152) · faster | 0.833 (0.769–0.890) · slower |
| Restyle and measure 1,000 rows | 4.795 | 4.298 | 12.570 | 0.896 (0.829–1.010) · unclear | 2.621 (2.433–2.805) · faster |
| Parse and aggregate 10,000 objects | 13.899 | 20.217 | 5.685 | 1.455 (1.307–1.621) · faster | 0.409 (0.356–0.475) · slower |
| Build, filter and sort 10,000 records | 20.907 | 27.811 | 5.547 | 1.330 (1.198–1.477) · faster | 0.265 (0.252–0.315) · slower |
| Repaint and capture 300 tiles | 9.465 | 9.404 | 42.590 | 0.994 (0.903–1.066) · unclear | 4.500 (4.194–4.816) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 2 | 4 |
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
