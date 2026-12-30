# Browser process tree memory

Each figure is a median over three fresh processes, in MiB. Each browser performed the same 96 replacements of a 1,000-row list or eight cycles of four framework operations. The driver verified rows and geometry before sampling.

Proportional set size (PSS) apportions shared mappings across the processes that use them. The comparison includes the browser and its live descendants. The driver checks process identity and membership before and after reading Linux smaps_rollup. The fixture server and controller are outside the measured tree. The peak is the largest observed PSS through the last sample. Shorter spikes may occur between samples. Summed RSS can double-count shared pages. The root column shows why sampling a launcher alone can understate memory use.

| Task | Browser | Processes | Loaded PSS | Last PSS | Peak PSS | Closed PSS | Last RSS | Root RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | Crowser | 1 | 52.49 | 90.47 | 90.47 | 58.05 | 92.53 | 92.53 |
| mount | Blood | 2 | 23.21 | 116.67 | 116.67 | 9.75 | 128.02 | 11.53 |
| mount | Chrome | 7 | 194.00 | 286.53 | 286.59 | 182.99 | 586.44 | 96.52 |
| template | Crowser | 1 | 51.98 | 72.66 | 72.66 | 55.85 | 74.57 | 74.57 |
| template | Blood | 2 | 22.79 | 108.99 | 108.99 | 10.50 | 121.41 | 12.20 |
| template | Chrome | 7 | 193.59 | 284.55 | 284.59 | 182.46 | 583.08 | 96.43 |
| react | Crowser | 1 | 82.69 | 105.91 | 105.91 | 64.28 | 107.93 | 107.93 |
| react | Blood | 2 | 41.05 | 86.74 | 86.74 | 41.97 | 98.76 | 11.69 |
| react | Chrome | 7 | 224.59 | 291.67 | 291.67 | 186.14 | 594.12 | 99.82 |
| preact | Crowser | 1 | 78.26 | 98.85 | 98.85 | 62.57 | 100.79 | 100.79 |
| preact | Blood | 2 | 36.09 | 79.29 | 79.29 | 39.44 | 91.88 | 11.65 |
| preact | Chrome | 7 | 219.78 | 292.77 | 292.77 | 186.10 | 595.75 | 99.86 |
| vue | Crowser | 1 | 79.07 | 93.37 | 97.09 | 61.79 | 95.31 | 95.31 |
| vue | Blood | 2 | 37.96 | 83.72 | 83.72 | 36.84 | 95.31 | 11.62 |
| vue | Chrome | 7 | 220.60 | 271.04 | 271.04 | 185.67 | 571.84 | 99.32 |
| svelte | Crowser | 1 | 83.60 | 100.47 | 100.47 | 63.31 | 102.66 | 102.66 |
| svelte | Blood | 2 | 38.97 | 66.38 | 66.38 | 46.67 | 79.16 | 11.67 |
| svelte | Chrome | 7 | 222.79 | 277.67 | 277.67 | 186.51 | 580.87 | 99.68 |

An idle local page loaded before the browser context closed. The closed sample followed 150 ms later. Collection and allocator behavior can vary across trials. These observations measure memory for these fixtures.

- [Crowser samples](crowser-tree.json) · SHA-256 `56f0380ec7cdcdaf126771526f34a9178045e62fe46cd01b175f7bf6a9dd15b9`
- [Blood samples](blood-tree.json) · SHA-256 `d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08`
- [Chrome samples](chrome-tree.json) · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
