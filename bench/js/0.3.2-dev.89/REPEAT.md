# Second interaction trial for Crowser 0.3.2-dev.89

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 18.468 | 9.491 | 16.212 | 0.514 (0.469–0.549) · slower | 0.878 (0.818–0.912) · slower |
| Parse and lay out a 1,000-row template | 13.436 | 7.073 | 15.134 | 0.526 (0.410–0.604) · slower | 1.126 (0.986–1.199) · unclear |
| Update 100 of 1,000 live rows | 3.475 | 3.385 | 5.319 | 0.974 (0.850–1.226) · unclear | 1.530 (1.398–1.752) · faster |
| Select and read 500 matching rows | 1.490 | 1.828 | 2.713 | 1.227 (1.098–1.469) · faster | 1.820 (1.615–2.052) · faster |
| Dispatch 1,000 bubbling events | 7.732 | 6.808 | 5.381 | 0.880 (0.758–1.070) · unclear | 0.696 (0.587–0.839) · slower |
| Restyle and measure 1,000 rows | 5.093 | 3.940 | 11.045 | 0.774 (0.702–0.989) · slower | 2.169 (2.029–2.596) · faster |
| Parse and aggregate 10,000 objects | 8.984 | 16.911 | 5.047 | 1.882 (1.660–2.335) · faster | 0.562 (0.493–0.730) · slower |
| Build, filter and sort 10,000 records | 17.784 | 25.046 | 5.404 | 1.408 (1.309–1.503) · faster | 0.304 (0.259–0.335) · slower |
| Repaint and capture 300 tiles | 8.779 | 9.242 | 43.179 | 1.053 (0.937–1.124) · unclear | 4.919 (4.381–5.282) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 3 | 3 |
| Chrome | 24 | 5 | 4 | 0 |
| Chrome | 48 | 4 | 4 | 1 |

Crowser was faster than Blood in both trials on the following interactions.

- Parse and aggregate 10,000 objects
- Build, filter and sort 10,000 records

Crowser was faster than Chrome in both trials on the following interactions.

- Update 100 of 1,000 live rows
- Select and read 500 matching rows
- Restyle and measure 1,000 rows
- Repaint and capture 300 tiles

The two runs share one host and test inputs. No samples were pooled. An inconclusive interval cannot establish equal speed. [Raw repeat](repeat-interactions.json) · [Lab method](../README.md)
