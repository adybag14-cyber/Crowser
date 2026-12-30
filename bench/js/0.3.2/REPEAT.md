# Second interaction trial for Crowser 0.3.2

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 18.159 | 8.945 | 15.400 | 0.493 (0.452–0.532) · slower | 0.848 (0.787–0.922) · slower |
| Parse and lay out a 1,000-row template | 13.007 | 6.333 | 14.032 | 0.487 (0.428–0.554) · slower | 1.079 (1.002–1.177) · faster |
| Update 100 of 1,000 live rows | 3.656 | 3.521 | 5.248 | 0.963 (0.818–1.117) · unclear | 1.435 (1.247–1.663) · faster |
| Select and read 500 matching rows | 1.474 | 1.775 | 2.529 | 1.204 (1.076–1.352) · faster | 1.715 (1.553–2.048) · faster |
| Dispatch 1,000 bubbling events | 7.949 | 7.497 | 5.334 | 0.943 (0.823–1.083) · unclear | 0.671 (0.592–0.775) · slower |
| Restyle and measure 1,000 rows | 4.722 | 3.703 | 11.732 | 0.784 (0.715–0.943) · slower | 2.485 (2.275–2.682) · faster |
| Parse and aggregate 10,000 objects | 9.434 | 17.811 | 5.124 | 1.888 (1.689–2.023) · faster | 0.543 (0.480–0.615) · slower |
| Build, filter and sort 10,000 records | 17.478 | 24.253 | 5.557 | 1.388 (1.238–1.446) · faster | 0.318 (0.273–0.376) · slower |
| Repaint and capture 300 tiles | 9.460 | 9.028 | 44.193 | 0.954 (0.859–1.028) · unclear | 4.671 (4.273–4.994) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 3 | 3 |
| Chrome | 24 | 5 | 4 | 0 |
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
