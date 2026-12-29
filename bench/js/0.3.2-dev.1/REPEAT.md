# Second interaction trial for Crowser 0.3.2-dev.1

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.178 | 9.434 | 16.167 | 0.583 (0.543–0.632) · slower | 0.999 (0.934–1.069) · unclear |
| Parse and lay out a 1,000-row template | 13.272 | 8.558 | 17.482 | 0.645 (0.605–0.708) · slower | 1.317 (1.235–1.388) · faster |
| Update 100 of 1,000 live rows | 3.401 | 3.637 | 5.454 | 1.069 (0.931–1.201) · unclear | 1.604 (1.312–1.828) · faster |
| Select and read 500 matching rows | 1.545 | 1.890 | 2.718 | 1.224 (1.077–1.397) · faster | 1.759 (1.556–2.001) · faster |
| Dispatch 1,000 bubbling events | 8.968 | 7.956 | 6.043 | 0.887 (0.782–1.003) · unclear | 0.674 (0.615–0.746) · slower |
| Restyle and measure 1,000 rows | 3.675 | 3.385 | 10.784 | 0.921 (0.755–1.043) · unclear | 2.935 (2.398–3.288) · faster |
| Parse and aggregate 10,000 objects | 13.587 | 18.390 | 5.629 | 1.354 (1.242–1.449) · faster | 0.414 (0.377–0.470) · slower |
| Build, filter and sort 10,000 records | 17.796 | 24.322 | 5.027 | 1.367 (1.252–1.455) · faster | 0.283 (0.248–0.337) · slower |
| Repaint and capture 300 tiles | 8.561 | 7.806 | 42.829 | 0.912 (0.847–1.079) · unclear | 5.003 (4.676–5.821) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 3 | 2 | 4 |
| Blood | 48 | 3 | 2 | 4 |
| Chrome | 24 | 5 | 3 | 1 |
| Chrome | 48 | 5 | 3 | 1 |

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
