# Browser memory in Crowser 0.3.2-dev.28

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 49.34 | 100.57 | 111.98 | 64.77 | 59.99 | 59.99 | 51.23 |
| template | 49.18 | 99.27 | 110.95 | 63.54 | 59.50 | 59.43 | 50.09 |
| react | 79.32 | 105.45 | 106.76 | 68.60 | 89.32 | 89.32 | 26.39 |
| preact | 74.14 | 100.52 | 101.53 | 63.78 | 85.89 | 85.89 | 26.35 |
| vue | 76.25 | 95.31 | 99.16 | 58.49 | 79.98 | 79.98 | 19.06 |
| svelte | 81.52 | 103.03 | 103.27 | 65.92 | 86.07 | 86.07 | 21.49 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 100.57 | +33.4% | 152.63 | 111.98 | +26.6% |
| template | 146.38 | 99.27 | +32.2% | 148.65 | 110.95 | +25.4% |
| react | 104.24 | 105.45 | -1.2% | 106.53 | 106.76 | -0.2% |
| preact | 97.89 | 100.52 | -2.7% | 100.27 | 101.53 | -1.3% |
| vue | 94.68 | 95.31 | -0.7% | 98.43 | 99.16 | -0.7% |
| svelte | 100.84 | 103.03 | -2.2% | 101.06 | 103.27 | -2.2% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
