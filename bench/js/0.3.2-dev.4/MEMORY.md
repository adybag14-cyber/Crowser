# Browser memory in Crowser 0.3.2-dev.4

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 44.21 | 104.11 | 113.42 | 72.76 | 54.02 | 54.02 | 59.73 |
| template | 44.15 | 112.80 | 117.71 | 81.88 | 54.21 | 54.21 | 68.65 |
| react | 73.60 | 98.50 | 100.91 | 66.37 | 84.76 | 84.76 | 25.13 |
| preact | 67.84 | 91.46 | 93.78 | 60.14 | 77.26 | 77.54 | 23.97 |
| vue | 70.76 | 92.67 | 94.57 | 61.02 | 74.92 | 74.92 | 21.70 |
| svelte | 75.55 | 98.82 | 99.19 | 67.00 | 82.67 | 82.67 | 23.11 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 104.11 | +31.1% | 152.63 | 113.42 | +25.7% |
| template | 146.38 | 112.80 | +22.9% | 148.65 | 117.71 | +20.8% |
| react | 104.24 | 98.50 | +5.5% | 106.53 | 100.91 | +5.3% |
| preact | 97.89 | 91.46 | +6.6% | 100.27 | 93.78 | +6.5% |
| vue | 94.68 | 92.67 | +2.1% | 98.43 | 94.57 | +3.9% |
| svelte | 100.84 | 98.82 | +2.0% | 101.06 | 99.19 | +1.9% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
