# Browser memory in Crowser 0.3.2-dev.39

Each row shows medians from three separate Linux x64 browser processes. The same tab replaces 1,000 rows 96 times, or runs eight update, move, filter and restore cycles through a production framework bundle. The driver checks geometry and the full row set after every operation.

All figures are MiB. Peak is the Linux resident high-water mark through the last verified operation. Last and anonymous are measured after the final check, before navigating to a blank local page. Closed is process RSS 150 ms after disposing the browser context.

| Workload | Loaded | Last | Peak | Anonymous | After navigation | Closed | Growth while open |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 53.98 | 98.73 | 106.90 | 58.37 | 59.71 | 57.38 | 44.48 |
| template | 54.34 | 100.47 | 109.55 | 60.33 | 62.55 | 61.04 | 46.14 |
| react | 84.69 | 109.30 | 110.80 | 67.87 | 67.53 | 65.65 | 24.34 |
| preact | 81.85 | 100.93 | 102.98 | 60.08 | 65.81 | 64.41 | 19.09 |
| vue | 80.59 | 99.17 | 101.43 | 58.11 | 66.54 | 64.65 | 18.61 |
| svelte | 85.20 | 105.50 | 105.84 | 64.38 | 69.16 | 66.60 | 20.32 |

## Change from [0.3.1](../0.3.1/MEMORY.md)

Positive savings mean lower RSS in the new build. The runs are descriptive and can vary with allocator reuse, garbage collection, page faults and host load.

| Workload | Earlier last | New last | Saved | Earlier peak | New peak | Peak saved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | 151.09 | 98.73 | +34.7% | 152.63 | 106.90 | +30.0% |
| template | 146.38 | 100.47 | +31.4% | 148.65 | 109.55 | +26.3% |
| react | 104.24 | 109.30 | -4.9% | 106.53 | 110.80 | -4.0% |
| preact | 97.89 | 100.93 | -3.1% | 100.27 | 102.98 | -2.7% |
| vue | 94.68 | 99.17 | -4.7% | 98.43 | 101.43 | -3.1% |
| svelte | 100.84 | 105.50 | -4.6% | 101.06 | 105.84 | -4.7% |

The Node driver and fixture server are outside the measured process. RSS includes mapped code, shared pages and allocator reserves. Growth while open is the median of each run’s last RSS minus loaded RSS. No collection was forced. These results alone cannot establish a leak. For timing comparisons see the separately balanced [interactions](README.md) and [framework trials](FRAMEWORKS.md).

[All samples](memory.json) · [Driver](../memory.mjs) · [Method](../README.md#browser-memory)
