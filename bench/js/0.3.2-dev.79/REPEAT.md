# Second interaction trial for Crowser 0.3.2-dev.79

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 21.272 | 9.507 | 16.637 | 0.447 (0.419–0.499) · slower | 0.782 (0.739–0.841) · slower |
| Parse and lay out a 1,000-row template | 14.336 | 7.985 | 17.109 | 0.557 (0.513–0.586) · slower | 1.193 (1.100–1.267) · faster |
| Update 100 of 1,000 live rows | 3.143 | 3.406 | 5.285 | 1.084 (0.930–1.275) · unclear | 1.681 (1.461–2.006) · faster |
| Select and read 500 matching rows | 1.902 | 2.074 | 2.853 | 1.091 (0.981–1.246) · unclear | 1.500 (1.410–1.693) · faster |
| Dispatch 1,000 bubbling events | 9.400 | 7.509 | 5.750 | 0.799 (0.718–0.979) · slower | 0.612 (0.548–0.735) · slower |
| Restyle and measure 1,000 rows | 5.161 | 3.477 | 11.372 | 0.674 (0.591–0.771) · slower | 2.204 (2.019–2.516) · faster |
| Parse and aggregate 10,000 objects | 11.307 | 18.480 | 5.333 | 1.634 (1.493–1.857) · faster | 0.472 (0.437–0.566) · slower |
| Build, filter and sort 10,000 records | 17.732 | 23.573 | 5.671 | 1.329 (1.269–1.420) · faster | 0.320 (0.297–0.353) · slower |
| Repaint and capture 300 tiles | 8.861 | 8.704 | 44.679 | 0.982 (0.906–1.092) · unclear | 5.042 (4.705–5.682) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 4 | 2 | 3 |
| Blood | 48 | 2 | 4 | 3 |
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
