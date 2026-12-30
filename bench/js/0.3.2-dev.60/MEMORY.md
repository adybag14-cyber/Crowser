# Browser memory in Crowser 0.3.2-dev.60

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 46.80 | 87.64 | 89.01 | 53.63 | 53.81 | 52.10 | 40.99 |
| template | 46.82 | 73.88 | 75.27 | 40.14 | 51.45 | 50.02 | 27.06 |
| react | 78.51 | 102.11 | 103.54 | 66.68 | 63.34 | 61.11 | 23.90 |
| preact | 73.47 | 94.25 | 96.66 | 59.29 | 58.98 | 57.11 | 20.66 |
| vue | 74.56 | 90.04 | 92.17 | 55.50 | 59.61 | 58.07 | 16.09 |
| svelte | 79.04 | 100.26 | 100.30 | 65.31 | 61.56 | 59.58 | 20.68 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 87.64 | +42.0% | 152.63 | 89.01 | +41.7% |
| template | 146.38 | 73.88 | +49.5% | 148.65 | 75.27 | +49.4% |
| react | 104.24 | 102.11 | +2.0% | 106.53 | 103.54 | +2.8% |
| preact | 97.89 | 94.25 | +3.7% | 100.27 | 96.66 | +3.6% |
| vue | 94.68 | 90.04 | +4.9% | 98.43 | 92.17 | +6.4% |
| svelte | 100.84 | 100.26 | +0.6% | 101.06 | 100.30 | +0.8% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
