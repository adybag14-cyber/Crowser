# Browser memory in Crowser 0.3.2-dev.79

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 46.45 | 79.12 | 80.71 | 45.44 | 53.66 | 51.63 | 32.45 |
| template | 46.33 | 67.59 | 68.84 | 34.20 | 51.89 | 50.17 | 21.27 |
| react | 76.20 | 97.97 | 100.10 | 62.96 | 60.43 | 58.27 | 22.03 |
| preact | 70.13 | 92.47 | 93.95 | 58.18 | 58.93 | 57.58 | 22.45 |
| vue | 71.50 | 87.89 | 90.89 | 53.34 | 57.94 | 56.09 | 15.49 |
| svelte | 78.31 | 98.84 | 98.95 | 63.77 | 62.70 | 60.46 | 20.53 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 79.12 | +47.6% | 152.63 | 80.71 | +47.1% |
| template | 146.38 | 67.59 | +53.8% | 148.65 | 68.84 | +53.7% |
| react | 104.24 | 97.97 | +6.0% | 106.53 | 100.10 | +6.0% |
| preact | 97.89 | 92.47 | +5.5% | 100.27 | 93.95 | +6.3% |
| vue | 94.68 | 87.89 | +7.2% | 98.43 | 90.89 | +7.7% |
| svelte | 100.84 | 98.84 | +2.0% | 101.06 | 98.95 | +2.1% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
