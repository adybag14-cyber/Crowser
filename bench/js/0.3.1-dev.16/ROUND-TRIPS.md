# Controller round trips in 0.3.1-dev.16

Each number is the median of six series. A series uses a fresh tab, two warmups and 12 measured interactions. The driver divides the measured duration by 12. All times are milliseconds per operation. It checks the returned results in all modes.

| Work | Separate, checked after each | Separate | Batch | Separate minus batch |
| --- | ---: | ---: | ---: | ---: |
| template | 12.261 | 12.192 | 11.518 | +0.674 |
| mount | 16.112 | 15.680 | 14.596 | +1.084 |
| patch | 3.795 | 3.053 | 2.629 | +0.425 |
| layout | 4.223 | 4.111 | 3.118 | +0.993 |
| events | — | 8.063 | 7.109 | +0.954 |
| query | — | 1.562 | 0.709 | +0.854 |
| models | — | 19.231 | 19.148 | +0.083 |
| json | — | 12.786 | 11.836 | +0.950 |

The checked mode reads every row after each request outside the timer. The separate and batch modes read all rows only at the end of a series. Each batch returns the results of all 12 operations in one reply. Non-list jobs have no row verification mode.

The difference includes transport, evaluation, result serialization, event-loop work and collection between requests. It cannot isolate any single cost. Use the [three-browser trial](README.md) for comparative performance.

[Samples](round-trips.json) · [Method](../README.md#controller-round-trips)
