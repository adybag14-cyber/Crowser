# Browser memory in Crowser 0.3.2

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 54.31 | 91.52 | 93.21 | 50.04 | 61.83 | 59.97 | 37.21 |
| template | 54.62 | 76.00 | 77.80 | 34.98 | 60.93 | 59.30 | 21.52 |
| react | 85.15 | 107.09 | 108.39 | 64.06 | 68.34 | 66.37 | 21.61 |
| preact | 79.89 | 100.38 | 103.63 | 58.36 | 67.02 | 65.05 | 20.22 |
| vue | 80.68 | 95.85 | 101.46 | 53.54 | 66.75 | 64.46 | 14.86 |
| svelte | 86.11 | 103.97 | 105.64 | 60.89 | 70.35 | 66.28 | 17.48 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 91.52 | +39.4% | 152.63 | 93.21 | +38.9% |
| template | 146.38 | 76.00 | +48.1% | 148.65 | 77.80 | +47.7% |
| react | 104.24 | 107.09 | -2.7% | 106.53 | 108.39 | -1.8% |
| preact | 97.89 | 100.38 | -2.5% | 100.27 | 103.63 | -3.4% |
| vue | 94.68 | 95.85 | -1.2% | 98.43 | 101.46 | -3.1% |
| svelte | 100.84 | 103.97 | -3.1% | 101.06 | 105.64 | -4.5% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
