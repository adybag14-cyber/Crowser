# Second interaction trial for Crowser 0.3.2-dev.61

Each browser repeated the nine interactions over 48 measured rounds after three warmups. The full sequence starts again at the original input. Both trials balance browser order and check each result. The [24-round primary trial](README.md) keeps its original scores.

Medians below are milliseconds from the second run. Each ratio divides the reference median by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.

| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.615 | 9.196 | 16.678 | 0.553 (0.527–0.626) · slower | 1.004 (0.958–1.103) · unclear |
| Parse and lay out a 1,000-row template | 11.741 | 7.961 | 17.423 | 0.678 (0.629–0.741) · slower | 1.484 (1.393–1.608) · faster |
| Update 100 of 1,000 live rows | 2.958 | 3.439 | 5.336 | 1.163 (1.002–1.263) · faster | 1.804 (1.527–2.009) · faster |
| Select and read 500 matching rows | 1.660 | 1.753 | 2.519 | 1.056 (0.934–1.174) · unclear | 1.517 (1.352–1.831) · faster |
| Dispatch 1,000 bubbling events | 8.280 | 8.125 | 6.295 | 0.981 (0.882–1.119) · unclear | 0.760 (0.663–0.910) · slower |
| Restyle and measure 1,000 rows | 4.285 | 3.987 | 11.985 | 0.931 (0.800–1.020) · unclear | 2.797 (2.415–3.127) · faster |
| Parse and aggregate 10,000 objects | 8.928 | 17.371 | 5.508 | 1.946 (1.722–2.207) · faster | 0.617 (0.521–0.737) · slower |
| Build, filter and sort 10,000 records | 21.641 | 30.929 | 6.844 | 1.429 (1.347–1.520) · faster | 0.316 (0.273–0.337) · slower |
| Repaint and capture 300 tiles | 10.446 | 9.888 | 44.141 | 0.947 (0.886–1.022) · unclear | 4.226 (4.058–4.730) · faster |

## Both trials

| Reference | Rounds | Crowser faster | Slower | Inconclusive |
| --- | ---: | ---: | ---: | ---: |
| Blood | 24 | 2 | 2 | 5 |
| Blood | 48 | 3 | 2 | 4 |
| Chrome | 24 | 5 | 2 | 2 |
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
