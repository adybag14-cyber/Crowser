# Browser memory in Crowser 0.3.1

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 42.99 | 151.09 | 152.63 | 120.40 | 68.61 | 68.61 | 108.10 |
| template | 42.96 | 146.38 | 148.65 | 116.34 | 66.16 | 66.16 | 103.60 |
| react | 75.81 | 104.24 | 106.53 | 72.02 | 87.88 | 87.88 | 28.43 |
| preact | 70.09 | 97.89 | 100.27 | 66.75 | 78.96 | 78.96 | 27.80 |
| vue | 71.55 | 94.68 | 98.43 | 63.12 | 75.44 | 75.44 | 23.13 |
| svelte | 75.21 | 100.84 | 101.06 | 69.50 | 82.96 | 82.96 | 25.76 |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
