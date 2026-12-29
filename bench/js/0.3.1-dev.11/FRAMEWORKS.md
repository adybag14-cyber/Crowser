# Framework rendering in Crowser 0.3.1-dev.11

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 447.03 | 160.43 | 159.70 | 0.359 (0.311–0.431) · slower | 0.357 (0.334–0.420) · slower |
| react 18.3.1 | update | 398.86 | 240.32 | 108.87 | 25.95 | 0.453 (0.375–0.505) · slower | 0.108 (0.094–0.117) · slower |
| react 18.3.1 | move | 491.55 | 313.27 | 117.43 | 38.56 | 0.375 (0.285–0.447) · slower | 0.123 (0.098–0.151) · slower |
| react 18.3.1 | filter | 234.59 | 170.01 | 53.20 | 20.49 | 0.313 (0.276–0.369) · slower | 0.121 (0.108–0.148) · slower |
| react 18.3.1 | restore | 420.65 | 324.61 | 93.56 | 25.56 | 0.288 (0.238–0.331) · slower | 0.079 (0.071–0.090) · slower |
| preact 10.28.2 | load | 481.00 | 342.27 | 111.15 | 122.95 | 0.325 (0.306–0.365) · slower | 0.359 (0.332–0.403) · slower |
| preact 10.28.2 | update | 328.09 | 217.78 | 65.25 | 19.08 | 0.300 (0.273–0.346) · slower | 0.088 (0.080–0.094) · slower |
| preact 10.28.2 | move | 534.59 | 326.74 | 132.52 | 31.07 | 0.406 (0.322–0.491) · slower | 0.095 (0.073–0.112) · slower |
| preact 10.28.2 | filter | 307.95 | 227.73 | 76.88 | 21.14 | 0.338 (0.302–0.417) · slower | 0.093 (0.089–0.112) · slower |
| preact 10.28.2 | restore | 503.19 | 342.65 | 123.46 | 25.74 | 0.360 (0.317–0.396) · slower | 0.075 (0.067–0.092) · slower |
| vue 3.0.0 | load | 276.49 | 211.31 | 90.25 | 118.48 | 0.427 (0.334–0.481) · slower | 0.561 (0.499–0.606) · slower |
| vue 3.0.0 | update | 173.86 | 117.31 | 51.18 | 14.38 | 0.436 (0.354–0.515) · slower | 0.123 (0.105–0.144) · slower |
| vue 3.0.0 | move | 194.77 | 122.59 | 46.98 | 23.30 | 0.383 (0.328–0.459) · slower | 0.190 (0.135–0.213) · slower |
| vue 3.0.0 | filter | 126.87 | 90.43 | 35.12 | 18.09 | 0.388 (0.338–0.506) · slower | 0.200 (0.183–0.230) · slower |
| vue 3.0.0 | restore | 225.34 | 136.25 | 50.99 | 18.40 | 0.374 (0.326–0.430) · slower | 0.135 (0.120–0.152) · slower |
| svelte 5.63.0 | load | 356.97 | 323.36 | 96.41 | 146.19 | 0.298 (0.264–0.363) · slower | 0.452 (0.397–0.508) · slower |
| svelte 5.63.0 | update | 54.44 | 36.46 | 16.17 | 10.75 | 0.443 (0.356–0.550) · slower | 0.295 (0.264–0.340) · slower |
| svelte 5.63.0 | move | 31.06 | 33.94 | 11.45 | 17.83 | 0.337 (0.299–0.377) · slower | 0.525 (0.448–0.592) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.27 | 13.87 | 17.39 | 0.490 (0.398–0.629) · slower | 0.615 (0.539–0.767) · slower |
| svelte 5.63.0 | restore | 150.92 | 145.19 | 33.76 | 23.88 | 0.233 (0.201–0.275) · slower | 0.164 (0.144–0.189) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
