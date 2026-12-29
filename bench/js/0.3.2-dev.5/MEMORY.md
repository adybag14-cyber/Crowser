# Browser memory in Crowser 0.3.2-dev.5

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 46.52 | 106.71 | 116.40 | 73.16 | 56.65 | 56.65 | 60.39 |
| template | 46.31 | 114.38 | 120.06 | 81.07 | 55.73 | 55.73 | 68.06 |
| react | 76.23 | 100.25 | 103.54 | 65.38 | 85.83 | 85.83 | 24.02 |
| preact | 70.45 | 93.96 | 96.48 | 60.25 | 79.91 | 79.91 | 23.66 |
| vue | 73.05 | 94.87 | 97.64 | 60.66 | 77.44 | 77.44 | 22.26 |
| svelte | 77.91 | 99.75 | 100.18 | 65.63 | 83.52 | 83.52 | 21.83 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 106.71 | +29.4% | 152.63 | 116.40 | +23.7% |
| template | 146.38 | 114.38 | +21.9% | 148.65 | 120.06 | +19.2% |
| react | 104.24 | 100.25 | +3.8% | 106.53 | 103.54 | +2.8% |
| preact | 97.89 | 93.96 | +4.0% | 100.27 | 96.48 | +3.8% |
| vue | 94.68 | 94.87 | -0.2% | 98.43 | 97.64 | +0.8% |
| svelte | 100.84 | 99.75 | +1.1% | 101.06 | 100.18 | +0.9% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
