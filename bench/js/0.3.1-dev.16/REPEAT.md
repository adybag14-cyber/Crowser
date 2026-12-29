# Second interaction trial for Crowser 0.3.1-dev.16

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 15.216 | 9.037 | 16.046 | 0.594 (0.549–0.643) · slower | 1.055 (0.971–1.105) · unclear |
| Parse and lay out a 1,000-row template | 12.125 | 7.756 | 16.430 | 0.640 (0.601–0.686) · slower | 1.355 (1.277–1.411) · faster |
| Update 100 of 1,000 live rows | 3.403 | 3.079 | 5.099 | 0.905 (0.790–1.119) · unclear | 1.498 (1.347–1.789) · faster |
| Select and read 500 matching rows | 1.696 | 1.923 | 2.503 | 1.134 (1.052–1.250) · faster | 1.476 (1.362–1.649) · faster |
| Dispatch 1,000 bubbling events | 8.085 | 7.620 | 6.253 | 0.942 (0.805–1.114) · unclear | 0.773 (0.651–0.915) · slower |
| Restyle and measure 1,000 rows | 3.663 | 3.058 | 9.511 | 0.835 (0.709–1.002) · unclear | 2.596 (2.226–3.070) · faster |
| Parse and aggregate 10,000 objects | 13.150 | 19.087 | 5.529 | 1.452 (1.221–1.691) · faster | 0.420 (0.352–0.479) · slower |
| Build, filter and sort 10,000 records | 17.552 | 22.824 | 6.394 | 1.300 (1.189–1.417) · faster | 0.364 (0.316–0.397) · slower |
| Repaint and capture 300 tiles | 7.998 | 8.079 | 42.508 | 1.010 (0.881–1.149) · unclear | 5.315 (4.717–5.916) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 2 | 5 |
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
