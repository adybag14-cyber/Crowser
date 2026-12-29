# Controller round trips in 0.3.1-dev.13

Each number is the median of six series. A series uses a fresh tab, two warmups and 12 measured interactions. The driver divides the measured duration by 12. All times are milliseconds per operation. It checks the returned results in all modes.

| Work | Separate, checked after each | Separate | Batch | Separate minus batch |
| --- | ---: | ---: | ---: | ---: |
| template | 14.102 | 13.754 | 12.646 | +1.108 |
| mount | 18.470 | 17.703 | 17.157 | +0.546 |
| patch | 3.571 | 3.426 | 2.209 | +1.216 |
| layout | 4.716 | 4.245 | 3.267 | +0.978 |
| events | — | 9.844 | 8.541 | +1.303 |
| query | — | 1.659 | 1.063 | +0.596 |
| models | — | 19.551 | 20.479 | -0.929 |
| json | — | 10.976 | 10.110 | +0.866 |

The checked mode reads every row after each request outside the timer. The separate and batch modes read all rows only at the end of a series. Each batch returns the results of all 12 operations in one reply. Non-list jobs have no row verification mode.

The difference includes transport, evaluation, result serialization, event-loop work and collection between requests. It cannot isolate any single cost. Use the [three-browser trial](README.md) for comparative performance.

[Samples](round-trips.json) · [Method](../README.md#controller-round-trips)
