# Browser memory in Crowser 0.3.2-dev.49

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 54.69 | 93.70 | 95.13 | 51.72 | 61.89 | 60.14 | 39.01 |
| template | 54.83 | 83.62 | 85.09 | 41.62 | 60.63 | 59.13 | 28.79 |
| react | 85.75 | 107.86 | 110.43 | 65.03 | 69.18 | 66.96 | 22.11 |
| preact | 79.42 | 99.72 | 100.61 | 57.54 | 66.30 | 63.91 | 20.30 |
| vue | 81.27 | 97.74 | 99.57 | 55.66 | 67.40 | 65.23 | 16.95 |
| svelte | 86.86 | 107.45 | 107.56 | 65.18 | 70.19 | 68.05 | 21.29 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 93.70 | +38.0% | 152.63 | 95.13 | +37.7% |
| template | 146.38 | 83.62 | +42.9% | 148.65 | 85.09 | +42.8% |
| react | 104.24 | 107.86 | -3.5% | 106.53 | 110.43 | -3.7% |
| preact | 97.89 | 99.72 | -1.9% | 100.27 | 100.61 | -0.3% |
| vue | 94.68 | 97.74 | -3.2% | 98.43 | 99.57 | -1.2% |
| svelte | 100.84 | 107.45 | -6.6% | 101.06 | 107.56 | -6.4% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
