# Framework rendering in Crowser 0.3.1-dev.14

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 459.59 | 166.74 | 151.99 | 0.363 (0.339–0.401) · slower | 0.331 (0.305–0.365) · slower |
| react 18.3.1 | update | 398.86 | 248.96 | 101.71 | 25.53 | 0.409 (0.350–0.445) · slower | 0.103 (0.090–0.111) · slower |
| react 18.3.1 | move | 491.55 | 330.06 | 95.70 | 36.28 | 0.290 (0.251–0.376) · slower | 0.110 (0.083–0.125) · slower |
| react 18.3.1 | filter | 234.59 | 189.85 | 43.18 | 22.59 | 0.227 (0.207–0.297) · slower | 0.119 (0.103–0.130) · slower |
| react 18.3.1 | restore | 420.65 | 317.82 | 79.86 | 24.58 | 0.251 (0.219–0.301) · slower | 0.077 (0.067–0.088) · slower |
| preact 10.28.2 | load | 481.00 | 344.51 | 98.57 | 115.15 | 0.286 (0.258–0.353) · slower | 0.334 (0.302–0.374) · slower |
| preact 10.28.2 | update | 328.09 | 209.11 | 57.03 | 19.41 | 0.273 (0.225–0.321) · slower | 0.093 (0.081–0.110) · slower |
| preact 10.28.2 | move | 534.59 | 327.34 | 109.96 | 30.37 | 0.336 (0.300–0.416) · slower | 0.093 (0.078–0.114) · slower |
| preact 10.28.2 | filter | 307.95 | 220.93 | 67.03 | 20.49 | 0.303 (0.264–0.357) · slower | 0.093 (0.085–0.103) · slower |
| preact 10.28.2 | restore | 503.19 | 326.36 | 98.13 | 25.69 | 0.301 (0.246–0.353) · slower | 0.079 (0.065–0.097) · slower |
| vue 3.0.0 | load | 276.49 | 238.96 | 93.63 | 119.31 | 0.392 (0.320–0.444) · slower | 0.499 (0.479–0.555) · slower |
| vue 3.0.0 | update | 173.86 | 115.93 | 52.44 | 14.79 | 0.452 (0.377–0.504) · slower | 0.128 (0.110–0.139) · slower |
| vue 3.0.0 | move | 194.77 | 136.96 | 53.01 | 25.65 | 0.387 (0.344–0.451) · slower | 0.187 (0.133–0.223) · slower |
| vue 3.0.0 | filter | 126.87 | 100.15 | 39.61 | 20.64 | 0.396 (0.348–0.437) · slower | 0.206 (0.179–0.233) · slower |
| vue 3.0.0 | restore | 225.34 | 148.65 | 54.50 | 17.36 | 0.367 (0.317–0.402) · slower | 0.117 (0.102–0.152) · slower |
| svelte 5.63.0 | load | 356.97 | 297.57 | 109.16 | 142.64 | 0.367 (0.320–0.389) · slower | 0.479 (0.419–0.543) · slower |
| svelte 5.63.0 | update | 54.44 | 37.15 | 17.52 | 11.30 | 0.472 (0.421–0.531) · slower | 0.304 (0.268–0.348) · slower |
| svelte 5.63.0 | move | 31.06 | 32.30 | 12.96 | 18.60 | 0.401 (0.343–0.483) · slower | 0.576 (0.482–0.676) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.04 | 12.83 | 17.11 | 0.458 (0.363–0.557) · slower | 0.610 (0.540–0.729) · slower |
| svelte 5.63.0 | restore | 150.92 | 133.52 | 32.49 | 23.77 | 0.243 (0.216–0.310) · slower | 0.178 (0.162–0.208) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
