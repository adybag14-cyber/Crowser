# Browser memory in Crowser 0.3.2-dev.1

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 43.05 | 103.02 | 112.24 | 72.29 | 52.70 | 52.70 | 59.61 |
| template | 43.39 | 111.30 | 117.36 | 80.46 | 53.16 | 53.16 | 67.91 |
| react | 75.75 | 101.14 | 101.80 | 68.84 | 85.97 | 85.97 | 25.29 |
| preact | 67.67 | 91.76 | 93.91 | 60.08 | 77.27 | 77.26 | 23.57 |
| vue | 69.84 | 92.08 | 94.09 | 60.79 | 74.16 | 74.16 | 22.24 |
| svelte | 73.85 | 96.92 | 97.54 | 64.93 | 79.98 | 79.98 | 22.75 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 103.02 | +31.8% | 152.63 | 112.24 | +26.5% |
| template | 146.38 | 111.30 | +24.0% | 148.65 | 117.36 | +21.0% |
| react | 104.24 | 101.14 | +3.0% | 106.53 | 101.80 | +4.4% |
| preact | 97.89 | 91.76 | +6.3% | 100.27 | 93.91 | +6.3% |
| vue | 94.68 | 92.08 | +2.7% | 98.43 | 94.09 | +4.4% |
| svelte | 100.84 | 96.92 | +3.9% | 101.06 | 97.54 | +3.5% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
