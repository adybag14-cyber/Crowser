# Framework rendering in Crowser 0.3.1-dev.13

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 404.70 | 141.84 | 143.63 | 0.350 (0.309–0.384) · slower | 0.355 (0.319–0.393) · slower |
| react 18.3.1 | update | 398.86 | 258.89 | 96.52 | 25.53 | 0.373 (0.304–0.419) · slower | 0.099 (0.093–0.109) · slower |
| react 18.3.1 | move | 491.55 | 300.90 | 92.63 | 35.12 | 0.308 (0.241–0.375) · slower | 0.117 (0.085–0.132) · slower |
| react 18.3.1 | filter | 234.59 | 162.85 | 42.37 | 20.51 | 0.260 (0.217–0.302) · slower | 0.126 (0.110–0.144) · slower |
| react 18.3.1 | restore | 420.65 | 302.36 | 74.50 | 23.27 | 0.246 (0.211–0.312) · slower | 0.077 (0.069–0.090) · slower |
| preact 10.28.2 | load | 481.00 | 298.33 | 91.14 | 113.70 | 0.305 (0.269–0.338) · slower | 0.381 (0.333–0.405) · slower |
| preact 10.28.2 | update | 328.09 | 201.57 | 55.35 | 19.10 | 0.275 (0.234–0.330) · slower | 0.095 (0.083–0.107) · slower |
| preact 10.28.2 | move | 534.59 | 333.55 | 116.99 | 29.11 | 0.351 (0.286–0.407) · slower | 0.087 (0.073–0.114) · slower |
| preact 10.28.2 | filter | 307.95 | 194.04 | 66.06 | 19.78 | 0.340 (0.283–0.404) · slower | 0.102 (0.094–0.116) · slower |
| preact 10.28.2 | restore | 503.19 | 320.40 | 97.33 | 20.21 | 0.304 (0.256–0.348) · slower | 0.063 (0.057–0.074) · slower |
| vue 3.0.0 | load | 276.49 | 189.92 | 86.79 | 108.70 | 0.457 (0.383–0.530) · slower | 0.572 (0.509–0.625) · slower |
| vue 3.0.0 | update | 173.86 | 114.85 | 46.16 | 14.24 | 0.402 (0.364–0.490) · slower | 0.124 (0.112–0.137) · slower |
| vue 3.0.0 | move | 194.77 | 134.23 | 52.92 | 25.19 | 0.394 (0.322–0.461) · slower | 0.188 (0.155–0.220) · slower |
| vue 3.0.0 | filter | 126.87 | 90.92 | 34.69 | 20.27 | 0.382 (0.322–0.453) · slower | 0.223 (0.187–0.264) · slower |
| vue 3.0.0 | restore | 225.34 | 143.54 | 49.84 | 16.16 | 0.347 (0.312–0.423) · slower | 0.113 (0.090–0.146) · slower |
| svelte 5.63.0 | load | 356.97 | 295.04 | 97.38 | 135.64 | 0.330 (0.290–0.422) · slower | 0.460 (0.392–0.493) · slower |
| svelte 5.63.0 | update | 54.44 | 32.34 | 15.33 | 11.41 | 0.474 (0.388–0.585) · slower | 0.353 (0.307–0.413) · slower |
| svelte 5.63.0 | move | 31.06 | 30.45 | 11.83 | 16.41 | 0.388 (0.326–0.451) · slower | 0.539 (0.456–0.655) · slower |
| svelte 5.63.0 | filter | 32.41 | 24.27 | 14.41 | 16.71 | 0.594 (0.500–0.669) · slower | 0.688 (0.575–0.734) · slower |
| svelte 5.63.0 | restore | 150.92 | 121.22 | 37.10 | 23.21 | 0.306 (0.249–0.352) · slower | 0.192 (0.163–0.207) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
