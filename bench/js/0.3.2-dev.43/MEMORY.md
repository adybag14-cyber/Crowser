# Browser memory in Crowser 0.3.2-dev.43

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 46.38 | 93.07 | 99.82 | 60.05 | 53.53 | 51.85 | 46.83 |
| template | 46.57 | 90.87 | 99.06 | 57.82 | 52.39 | 51.01 | 43.69 |
| react | 77.70 | 100.63 | 102.57 | 65.95 | 59.00 | 57.27 | 22.97 |
| preact | 73.80 | 95.65 | 97.12 | 61.81 | 57.81 | 56.05 | 21.85 |
| vue | 72.06 | 92.21 | 94.47 | 57.70 | 59.57 | 57.54 | 19.97 |
| svelte | 77.94 | 99.95 | 100.10 | 65.84 | 61.44 | 59.06 | 22.02 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 93.07 | +38.4% | 152.63 | 99.82 | +34.6% |
| template | 146.38 | 90.87 | +37.9% | 148.65 | 99.06 | +33.4% |
| react | 104.24 | 100.63 | +3.5% | 106.53 | 102.57 | +3.7% |
| preact | 97.89 | 95.65 | +2.3% | 100.27 | 97.12 | +3.1% |
| vue | 94.68 | 92.21 | +2.6% | 98.43 | 94.47 | +4.0% |
| svelte | 100.84 | 99.95 | +0.9% | 101.06 | 100.10 | +1.0% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
