# Framework rendering in Crowser 0.3.1-dev.3

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 482.51 | 129.85 | 145.47 | 0.269 (0.245–0.290) · slower | 0.301 (0.259–0.328) · slower |
| react 18.3.1 | update | 398.86 | 311.13 | 79.04 | 24.69 | 0.254 (0.226–0.297) · slower | 0.079 (0.071–0.091) · slower |
| react 18.3.1 | move | 491.55 | 340.74 | 87.58 | 30.66 | 0.257 (0.216–0.311) · slower | 0.090 (0.069–0.114) · slower |
| react 18.3.1 | filter | 234.59 | 172.98 | 41.09 | 19.05 | 0.238 (0.211–0.276) · slower | 0.110 (0.100–0.126) · slower |
| react 18.3.1 | restore | 420.65 | 314.06 | 70.55 | 22.35 | 0.225 (0.208–0.238) · slower | 0.071 (0.065–0.083) · slower |
| preact 10.28.2 | load | 481.00 | 329.93 | 84.81 | 105.36 | 0.257 (0.244–0.277) · slower | 0.319 (0.305–0.345) · slower |
| preact 10.28.2 | update | 328.09 | 232.29 | 48.37 | 18.32 | 0.208 (0.186–0.237) · slower | 0.079 (0.074–0.093) · slower |
| preact 10.28.2 | move | 534.59 | 359.45 | 114.29 | 30.92 | 0.318 (0.243–0.345) · slower | 0.086 (0.058–0.099) · slower |
| preact 10.28.2 | filter | 307.95 | 223.68 | 58.66 | 18.15 | 0.262 (0.241–0.292) · slower | 0.081 (0.074–0.090) · slower |
| preact 10.28.2 | restore | 503.19 | 340.10 | 88.64 | 21.74 | 0.261 (0.246–0.281) · slower | 0.064 (0.058–0.073) · slower |
| vue 3.0.0 | load | 276.49 | 212.60 | 76.01 | 109.41 | 0.358 (0.284–0.413) · slower | 0.515 (0.394–0.568) · slower |
| vue 3.0.0 | update | 173.86 | 128.95 | 45.43 | 12.15 | 0.352 (0.303–0.410) · slower | 0.094 (0.079–0.121) · slower |
| vue 3.0.0 | move | 194.77 | 133.80 | 46.75 | 21.29 | 0.349 (0.302–0.390) · slower | 0.159 (0.138–0.187) · slower |
| vue 3.0.0 | filter | 126.87 | 95.54 | 30.65 | 18.97 | 0.321 (0.280–0.389) · slower | 0.199 (0.170–0.223) · slower |
| vue 3.0.0 | restore | 225.34 | 152.08 | 44.03 | 16.91 | 0.290 (0.260–0.323) · slower | 0.111 (0.092–0.137) · slower |
| svelte 5.63.0 | load | 356.97 | 310.40 | 89.79 | 136.24 | 0.289 (0.262–0.330) · slower | 0.439 (0.383–0.474) · slower |
| svelte 5.63.0 | update | 54.44 | 36.35 | 13.89 | 11.59 | 0.382 (0.327–0.446) · slower | 0.319 (0.272–0.366) · slower |
| svelte 5.63.0 | move | 31.06 | 29.38 | 11.15 | 16.38 | 0.379 (0.290–0.459) · slower | 0.557 (0.376–0.673) · slower |
| svelte 5.63.0 | filter | 32.41 | 29.93 | 10.24 | 15.05 | 0.342 (0.293–0.443) · slower | 0.503 (0.432–0.625) · slower |
| svelte 5.63.0 | restore | 150.92 | 135.64 | 30.34 | 20.94 | 0.224 (0.191–0.236) · slower | 0.154 (0.119–0.182) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
