# Framework rendering in Crowser 0.3.1-dev.7

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 459.54 | 154.53 | 145.93 | 0.336 (0.298–0.397) · slower | 0.318 (0.298–0.376) · slower |
| react 18.3.1 | update | 398.86 | 265.47 | 88.83 | 25.95 | 0.335 (0.295–0.356) · slower | 0.098 (0.081–0.107) · slower |
| react 18.3.1 | move | 491.55 | 333.57 | 107.75 | 37.17 | 0.323 (0.273–0.404) · slower | 0.111 (0.104–0.136) · slower |
| react 18.3.1 | filter | 234.59 | 172.63 | 44.67 | 21.05 | 0.259 (0.210–0.325) · slower | 0.122 (0.110–0.145) · slower |
| react 18.3.1 | restore | 420.65 | 285.27 | 80.81 | 23.83 | 0.283 (0.216–0.318) · slower | 0.084 (0.070–0.090) · slower |
| preact 10.28.2 | load | 481.00 | 333.49 | 98.53 | 105.83 | 0.295 (0.242–0.393) · slower | 0.317 (0.294–0.376) · slower |
| preact 10.28.2 | update | 328.09 | 203.93 | 54.92 | 17.82 | 0.269 (0.230–0.284) · slower | 0.087 (0.078–0.097) · slower |
| preact 10.28.2 | move | 534.59 | 363.10 | 112.11 | 28.88 | 0.309 (0.251–0.343) · slower | 0.080 (0.068–0.095) · slower |
| preact 10.28.2 | filter | 307.95 | 218.23 | 57.32 | 22.02 | 0.263 (0.247–0.290) · slower | 0.101 (0.091–0.115) · slower |
| preact 10.28.2 | restore | 503.19 | 350.04 | 96.91 | 23.54 | 0.277 (0.245–0.296) · slower | 0.067 (0.057–0.073) · slower |
| vue 3.0.0 | load | 276.49 | 198.37 | 98.88 | 118.16 | 0.498 (0.368–0.577) · slower | 0.596 (0.525–0.658) · slower |
| vue 3.0.0 | update | 173.86 | 121.70 | 47.45 | 14.53 | 0.390 (0.345–0.497) · slower | 0.119 (0.102–0.148) · slower |
| vue 3.0.0 | move | 194.77 | 126.51 | 55.58 | 20.81 | 0.439 (0.360–0.520) · slower | 0.165 (0.142–0.224) · slower |
| vue 3.0.0 | filter | 126.87 | 90.82 | 39.24 | 19.81 | 0.432 (0.338–0.544) · slower | 0.218 (0.189–0.272) · slower |
| vue 3.0.0 | restore | 225.34 | 148.70 | 54.35 | 18.63 | 0.366 (0.322–0.470) · slower | 0.125 (0.113–0.182) · slower |
| svelte 5.63.0 | load | 356.97 | 304.46 | 110.61 | 145.67 | 0.363 (0.293–0.404) · slower | 0.478 (0.412–0.509) · slower |
| svelte 5.63.0 | update | 54.44 | 33.29 | 14.53 | 11.58 | 0.436 (0.394–0.516) · slower | 0.348 (0.296–0.371) · slower |
| svelte 5.63.0 | move | 31.06 | 32.36 | 13.10 | 18.62 | 0.405 (0.282–0.487) · slower | 0.575 (0.426–0.669) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.83 | 13.60 | 17.03 | 0.472 (0.331–0.584) · slower | 0.591 (0.481–0.656) · slower |
| svelte 5.63.0 | restore | 150.92 | 139.93 | 31.94 | 23.38 | 0.228 (0.193–0.281) · slower | 0.167 (0.132–0.195) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
