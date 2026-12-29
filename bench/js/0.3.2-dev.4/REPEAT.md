# Second interaction trial for Crowser 0.3.2-dev.4

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.562 | 10.368 | 16.866 | 0.626 (0.568–0.651) · slower | 1.018 (0.952–1.076) · unclear |
| Parse and lay out a 1,000-row template | 11.668 | 7.547 | 15.521 | 0.647 (0.560–0.683) · slower | 1.330 (1.233–1.410) · faster |
| Update 100 of 1,000 live rows | 3.299 | 3.518 | 5.335 | 1.066 (0.934–1.186) · unclear | 1.617 (1.439–1.832) · faster |
| Select and read 500 matching rows | 1.512 | 1.697 | 2.691 | 1.123 (0.955–1.236) · unclear | 1.780 (1.462–1.857) · faster |
| Dispatch 1,000 bubbling events | 8.107 | 6.126 | 5.115 | 0.756 (0.650–0.920) · slower | 0.631 (0.544–0.721) · slower |
| Restyle and measure 1,000 rows | 4.605 | 3.412 | 11.107 | 0.741 (0.632–0.935) · slower | 2.412 (2.122–3.108) · faster |
| Parse and aggregate 10,000 objects | 12.651 | 16.516 | 4.728 | 1.306 (1.211–1.436) · faster | 0.374 (0.336–0.422) · slower |
| Build, filter and sort 10,000 records | 21.673 | 25.674 | 5.978 | 1.185 (1.091–1.359) · faster | 0.276 (0.241–0.325) · slower |
| Repaint and capture 300 tiles | 8.058 | 7.930 | 43.201 | 0.984 (0.853–1.179) · unclear | 5.361 (4.770–6.209) · faster |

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
