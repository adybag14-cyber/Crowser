# Second interaction trial for Crowser 0.3.2-dev.60

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 19.274 | 9.880 | 16.633 | 0.513 (0.460–0.570) · slower | 0.863 (0.811–0.900) · slower |
| Parse and lay out a 1,000-row template | 12.898 | 7.656 | 16.372 | 0.594 (0.542–0.653) · slower | 1.269 (1.176–1.329) · faster |
| Update 100 of 1,000 live rows | 3.489 | 3.508 | 5.329 | 1.005 (0.900–1.111) · unclear | 1.527 (1.389–1.679) · faster |
| Select and read 500 matching rows | 1.633 | 1.868 | 2.513 | 1.143 (1.013–1.231) · faster | 1.539 (1.358–1.719) · faster |
| Dispatch 1,000 bubbling events | 8.489 | 5.898 | 4.986 | 0.695 (0.593–0.846) · slower | 0.587 (0.510–0.689) · slower |
| Restyle and measure 1,000 rows | 4.787 | 3.470 | 10.441 | 0.725 (0.633–0.851) · slower | 2.181 (2.012–2.453) · faster |
| Parse and aggregate 10,000 objects | 10.102 | 19.028 | 5.733 | 1.883 (1.733–2.062) · faster | 0.567 (0.481–0.626) · slower |
| Build, filter and sort 10,000 records | 18.366 | 23.197 | 5.628 | 1.263 (1.190–1.367) · faster | 0.306 (0.274–0.358) · slower |
| Repaint and capture 300 tiles | 8.982 | 8.335 | 44.108 | 0.928 (0.853–1.071) · unclear | 4.911 (4.591–5.388) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 4 | 2 |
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
