# Framework rendering in Crowser 0.3.1-dev.10

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 486.37 | 156.59 | 146.39 | 0.322 (0.276–0.340) · slower | 0.301 (0.278–0.332) · slower |
| react 18.3.1 | update | 398.86 | 286.66 | 99.62 | 25.85 | 0.348 (0.302–0.396) · slower | 0.090 (0.082–0.102) · slower |
| react 18.3.1 | move | 491.55 | 311.69 | 113.84 | 38.70 | 0.365 (0.260–0.477) · slower | 0.124 (0.093–0.155) · slower |
| react 18.3.1 | filter | 234.59 | 150.87 | 47.72 | 20.88 | 0.316 (0.255–0.373) · slower | 0.138 (0.118–0.163) · slower |
| react 18.3.1 | restore | 420.65 | 305.44 | 89.21 | 23.48 | 0.292 (0.238–0.300) · slower | 0.077 (0.067–0.085) · slower |
| preact 10.28.2 | load | 481.00 | 300.52 | 102.32 | 111.36 | 0.340 (0.279–0.421) · slower | 0.371 (0.332–0.438) · slower |
| preact 10.28.2 | update | 328.09 | 210.73 | 60.27 | 18.29 | 0.286 (0.242–0.311) · slower | 0.087 (0.078–0.093) · slower |
| preact 10.28.2 | move | 534.59 | 313.71 | 115.50 | 35.41 | 0.368 (0.310–0.460) · slower | 0.113 (0.066–0.143) · slower |
| preact 10.28.2 | filter | 307.95 | 180.91 | 65.64 | 19.58 | 0.363 (0.275–0.397) · slower | 0.108 (0.081–0.140) · slower |
| preact 10.28.2 | restore | 503.19 | 309.60 | 94.76 | 21.63 | 0.306 (0.258–0.357) · slower | 0.070 (0.057–0.081) · slower |
| vue 3.0.0 | load | 276.49 | 226.68 | 97.12 | 117.98 | 0.428 (0.389–0.518) · slower | 0.520 (0.485–0.648) · slower |
| vue 3.0.0 | update | 173.86 | 110.93 | 56.96 | 14.58 | 0.513 (0.434–0.589) · slower | 0.131 (0.100–0.155) · slower |
| vue 3.0.0 | move | 194.77 | 128.10 | 51.22 | 25.30 | 0.400 (0.353–0.469) · slower | 0.197 (0.162–0.232) · slower |
| vue 3.0.0 | filter | 126.87 | 92.26 | 42.22 | 20.37 | 0.458 (0.382–0.514) · slower | 0.221 (0.189–0.254) · slower |
| vue 3.0.0 | restore | 225.34 | 160.86 | 57.19 | 20.49 | 0.356 (0.329–0.393) · slower | 0.127 (0.119–0.154) · slower |
| svelte 5.63.0 | load | 356.97 | 302.60 | 101.85 | 142.33 | 0.337 (0.291–0.435) · slower | 0.470 (0.391–0.572) · slower |
| svelte 5.63.0 | update | 54.44 | 37.06 | 15.59 | 10.63 | 0.421 (0.344–0.540) · slower | 0.287 (0.249–0.387) · slower |
| svelte 5.63.0 | move | 31.06 | 33.87 | 13.10 | 18.62 | 0.387 (0.344–0.475) · slower | 0.550 (0.498–0.649) · slower |
| svelte 5.63.0 | filter | 32.41 | 30.16 | 12.59 | 17.76 | 0.418 (0.333–0.470) · slower | 0.589 (0.472–0.622) · slower |
| svelte 5.63.0 | restore | 150.92 | 135.54 | 34.00 | 23.86 | 0.251 (0.196–0.280) · slower | 0.176 (0.154–0.205) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
