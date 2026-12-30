# Browser memory in Crowser 0.3.2-dev.18

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 45.29 | 97.62 | 109.41 | 65.59 | 57.14 | 57.14 | 52.33 |
| template | 45.92 | 95.94 | 107.96 | 63.78 | 56.06 | 56.00 | 49.82 |
| react | 75.35 | 100.18 | 102.52 | 66.42 | 85.72 | 85.72 | 24.55 |
| preact | 70.39 | 94.82 | 97.15 | 61.79 | 80.68 | 80.68 | 24.82 |
| vue | 72.30 | 92.40 | 96.83 | 59.33 | 77.85 | 77.85 | 20.10 |
| svelte | 77.33 | 99.15 | 99.41 | 66.00 | 83.77 | 83.77 | 21.82 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 97.62 | +35.4% | 152.63 | 109.41 | +28.3% |
| template | 146.38 | 95.94 | +34.5% | 148.65 | 107.96 | +27.4% |
| react | 104.24 | 100.18 | +3.9% | 106.53 | 102.52 | +3.8% |
| preact | 97.89 | 94.82 | +3.1% | 100.27 | 97.15 | +3.1% |
| vue | 94.68 | 92.40 | +2.4% | 98.43 | 96.83 | +1.6% |
| svelte | 100.84 | 99.15 | +1.7% | 101.06 | 99.41 | +1.6% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
