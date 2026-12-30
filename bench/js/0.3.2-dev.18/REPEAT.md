# Second interaction trial for Crowser 0.3.2-dev.18

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.205 | 9.702 | 16.975 | 0.564 (0.498–0.613) · slower | 0.987 (0.882–1.023) · unclear |
| Parse and lay out a 1,000-row template | 11.793 | 7.327 | 16.440 | 0.621 (0.555–0.668) · slower | 1.394 (1.292–1.474) · faster |
| Update 100 of 1,000 live rows | 3.473 | 3.721 | 5.798 | 1.071 (0.940–1.173) · unclear | 1.669 (1.507–1.903) · faster |
| Select and read 500 matching rows | 1.907 | 2.075 | 2.841 | 1.088 (1.014–1.200) · faster | 1.490 (1.385–1.631) · faster |
| Dispatch 1,000 bubbling events | 9.922 | 8.714 | 6.291 | 0.878 (0.771–1.006) · unclear | 0.634 (0.588–0.696) · slower |
| Restyle and measure 1,000 rows | 4.066 | 3.295 | 10.617 | 0.810 (0.746–0.947) · slower | 2.611 (2.336–2.972) · faster |
| Parse and aggregate 10,000 objects | 11.303 | 19.472 | 5.890 | 1.723 (1.585–1.865) · faster | 0.521 (0.419–0.547) · slower |
| Build, filter and sort 10,000 records | 21.624 | 26.635 | 6.449 | 1.232 (1.122–1.376) · faster | 0.298 (0.262–0.331) · slower |
| Repaint and capture 300 tiles | 8.874 | 8.096 | 42.337 | 0.912 (0.815–0.991) · slower | 4.771 (4.484–5.248) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 4 | 2 |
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
