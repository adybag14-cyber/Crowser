# Browser memory in Crowser 0.3.2-dev.89

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 54.67 | 91.75 | 93.38 | 50.13 | 62.32 | 60.41 | 37.53 |
| template | 54.39 | 74.87 | 76.63 | 33.95 | 59.92 | 58.49 | 20.72 |
| react | 84.14 | 107.66 | 108.21 | 64.86 | 69.83 | 67.41 | 23.52 |
| preact | 80.53 | 103.46 | 103.84 | 61.14 | 70.00 | 68.01 | 22.53 |
| vue | 79.10 | 97.12 | 100.23 | 54.80 | 67.35 | 65.53 | 16.07 |
| svelte | 85.27 | 102.63 | 104.01 | 60.61 | 69.44 | 65.34 | 17.86 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 91.75 | +39.3% | 152.63 | 93.38 | +38.8% |
| template | 146.38 | 74.87 | +48.9% | 148.65 | 76.63 | +48.4% |
| react | 104.24 | 107.66 | -3.3% | 106.53 | 108.21 | -1.6% |
| preact | 97.89 | 103.46 | -5.7% | 100.27 | 103.84 | -3.6% |
| vue | 94.68 | 97.12 | -2.6% | 98.43 | 100.23 | -1.8% |
| svelte | 100.84 | 102.63 | -1.8% | 101.06 | 104.01 | -2.9% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
