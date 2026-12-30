# Second interaction trial for Crowser 0.3.2-dev.43

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.881 | 9.498 | 16.498 | 0.531 (0.501–0.586) · slower | 0.923 (0.874–0.981) · slower |
| Parse and lay out a 1,000-row template | 11.760 | 7.792 | 16.698 | 0.663 (0.585–0.742) · slower | 1.420 (1.292–1.553) · faster |
| Update 100 of 1,000 live rows | 3.265 | 3.186 | 5.367 | 0.976 (0.882–1.185) · unclear | 1.644 (1.482–2.031) · faster |
| Select and read 500 matching rows | 1.895 | 1.920 | 2.643 | 1.013 (0.903–1.155) · unclear | 1.394 (1.187–1.579) · faster |
| Dispatch 1,000 bubbling events | 9.158 | 7.326 | 6.442 | 0.800 (0.723–0.874) · slower | 0.703 (0.625–0.785) · slower |
| Restyle and measure 1,000 rows | 3.827 | 3.017 | 9.991 | 0.788 (0.698–0.902) · slower | 2.611 (2.337–3.000) · faster |
| Parse and aggregate 10,000 objects | 10.368 | 17.139 | 4.755 | 1.653 (1.551–1.908) · faster | 0.459 (0.412–0.537) · slower |
| Build, filter and sort 10,000 records | 18.765 | 22.327 | 5.837 | 1.190 (1.106–1.331) · faster | 0.311 (0.262–0.332) · slower |
| Repaint and capture 300 tiles | 8.077 | 7.609 | 43.578 | 0.942 (0.884–1.086) · unclear | 5.396 (4.994–5.919) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 2 | 5 |
| Blood | 48 | 2 | 4 | 3 |
| Chrome | 24 | 5 | 3 | 1 |
| Chrome | 48 | 5 | 4 | 0 |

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
