# Second interaction trial for Crowser 0.3.2-dev.49

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 19.345 | 9.541 | 16.667 | 0.493 (0.463–0.547) · slower | 0.862 (0.819–0.943) · slower |
| Parse and lay out a 1,000-row template | 12.538 | 6.781 | 14.697 | 0.541 (0.473–0.594) · slower | 1.172 (1.073–1.258) · faster |
| Update 100 of 1,000 live rows | 2.970 | 2.914 | 5.274 | 0.981 (0.839–1.147) · unclear | 1.776 (1.422–2.044) · faster |
| Select and read 500 matching rows | 1.518 | 1.876 | 2.529 | 1.236 (1.069–1.440) · faster | 1.666 (1.438–1.818) · faster |
| Dispatch 1,000 bubbling events | 7.252 | 5.980 | 4.915 | 0.825 (0.691–1.064) · unclear | 0.678 (0.608–0.846) · slower |
| Restyle and measure 1,000 rows | 4.562 | 3.498 | 11.056 | 0.767 (0.661–0.875) · slower | 2.423 (2.108–2.619) · faster |
| Parse and aggregate 10,000 objects | 9.703 | 16.610 | 4.908 | 1.712 (1.540–1.904) · faster | 0.506 (0.413–0.622) · slower |
| Build, filter and sort 10,000 records | 20.145 | 24.056 | 5.612 | 1.194 (1.111–1.287) · faster | 0.279 (0.246–0.306) · slower |
| Repaint and capture 300 tiles | 7.922 | 7.368 | 41.696 | 0.930 (0.813–1.099) · unclear | 5.264 (4.835–6.103) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 3 | 4 |
| Blood | 48 | 3 | 3 | 3 |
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
