# Browser process tree memory

Each figure is a median over three fresh processes, in MiB. Each browser performed the same 96 replacements of a 1,000-row list or eight cycles of four framework operations. The driver verified rows and geometry before sampling.

Proportional set size (PSS) apportions shared mappings across the processes that use them. The comparison includes the browser and its live descendants. The driver checks process identity and membership before and after reading Linux smaps_rollup. The fixture server and controller are outside the measured tree. The peak is the largest observed PSS through the last sample. Shorter spikes may occur between samples. Summed RSS can double-count shared pages. The root column shows why sampling a launcher alone can understate memory use.

| Task | Browser | Processes | Loaded PSS | Last PSS | Peak PSS | Closed PSS | Last RSS | Root RSS |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| mount | Crowser | 1 | 55.58 | 78.88 | 104.00 | 58.35 | 80.75 | 80.75 |
| mount | Blood | 2 | 23.43 | 110.61 | 110.61 | 8.02 | 120.14 | 9.33 |
| mount | Chrome | 7 | 196.02 | 302.24 | 302.47 | 184.57 | 594.35 | 95.76 |
| template | Crowser | 1 | 55.73 | 77.14 | 101.96 | 58.57 | 78.85 | 78.85 |
| template | Blood | 2 | 23.24 | 108.47 | 108.47 | 8.00 | 117.70 | 9.27 |
| template | Chrome | 7 | 196.20 | 286.67 | 286.93 | 185.17 | 577.12 | 95.62 |
| react | Crowser | 1 | 84.61 | 127.87 | 137.58 | 66.57 | 129.73 | 129.73 |
| react | Blood | 2 | 38.33 | 83.25 | 83.25 | 41.43 | 92.84 | 9.53 |
| react | Chrome | 7 | 226.97 | 294.43 | 294.43 | 188.77 | 591.96 | 98.84 |
| preact | Crowser | 1 | 80.41 | 128.74 | 136.01 | 64.15 | 130.65 | 130.65 |
| preact | Blood | 2 | 36.53 | 82.64 | 82.64 | 36.83 | 92.29 | 9.51 |
| preact | Chrome | 7 | 222.75 | 304.81 | 304.81 | 188.48 | 601.09 | 98.13 |
| vue | Crowser | 1 | 80.62 | 123.76 | 131.18 | 65.43 | 125.67 | 125.67 |
| vue | Blood | 2 | 35.73 | 71.38 | 71.38 | 41.44 | 80.74 | 9.56 |
| vue | Chrome | 7 | 223.88 | 272.42 | 272.42 | 188.00 | 569.01 | 98.85 |
| svelte | Crowser | 1 | 83.14 | 116.67 | 116.67 | 65.14 | 118.71 | 118.71 |
| svelte | Blood | 2 | 37.03 | 65.16 | 65.16 | 47.56 | 74.59 | 9.38 |
| svelte | Chrome | 7 | 224.60 | 282.56 | 282.56 | 188.42 | 580.08 | 98.88 |

An idle local page loaded before the browser context closed. The closed sample followed 150 ms later. Collection and allocator behavior can vary across trials. These observations measure memory for these fixtures.

- [Crowser samples](crowser-tree.json) · SHA-256 `4c3df9992542da6aa2a835679311f0e74e42fab91f3ce2dddcd2dc7f614a744a`
- [Blood samples](blood-tree.json) · SHA-256 `54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef`
- [Chrome samples](chrome-tree.json) · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
