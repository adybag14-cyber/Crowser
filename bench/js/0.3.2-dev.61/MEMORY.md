# Browser memory in Crowser 0.3.2-dev.61

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 40.19 | 79.13 | 80.85 | 52.05 | 46.48 | 44.89 | 39.29 |
| template | 39.95 | 67.89 | 69.17 | 40.89 | 45.44 | 43.57 | 27.95 |
| react | 72.41 | 93.55 | 96.01 | 63.60 | 55.45 | 53.19 | 21.14 |
| preact | 66.93 | 86.75 | 88.68 | 58.07 | 52.04 | 49.97 | 19.82 |
| vue | 67.85 | 84.17 | 86.68 | 55.38 | 53.23 | 51.50 | 16.52 |
| svelte | 72.92 | 94.60 | 94.75 | 65.54 | 55.79 | 53.74 | 21.31 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 79.13 | +47.6% | 152.63 | 80.85 | +47.0% |
| template | 146.38 | 67.89 | +53.6% | 148.65 | 69.17 | +53.5% |
| react | 104.24 | 93.55 | +10.2% | 106.53 | 96.01 | +9.9% |
| preact | 97.89 | 86.75 | +11.4% | 100.27 | 88.68 | +11.6% |
| vue | 94.68 | 84.17 | +11.1% | 98.43 | 86.68 | +11.9% |
| svelte | 100.84 | 94.60 | +6.2% | 101.06 | 94.75 | +6.2% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
