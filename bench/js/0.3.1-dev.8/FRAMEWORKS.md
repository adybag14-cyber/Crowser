# Framework rendering in Crowser 0.3.1-dev.8

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 434.39 | 143.54 | 158.91 | 0.330 (0.258–0.403) · slower | 0.366 (0.298–0.417) · slower |
| react 18.3.1 | update | 398.86 | 258.22 | 102.32 | 24.12 | 0.396 (0.311–0.497) · slower | 0.093 (0.080–0.108) · slower |
| react 18.3.1 | move | 491.55 | 368.53 | 105.46 | 39.48 | 0.286 (0.222–0.383) · slower | 0.107 (0.088–0.125) · slower |
| react 18.3.1 | filter | 234.59 | 156.21 | 48.88 | 22.88 | 0.313 (0.235–0.380) · slower | 0.146 (0.109–0.189) · slower |
| react 18.3.1 | restore | 420.65 | 318.31 | 89.78 | 25.60 | 0.282 (0.201–0.373) · slower | 0.080 (0.066–0.105) · slower |
| preact 10.28.2 | load | 481.00 | 329.23 | 103.13 | 114.84 | 0.313 (0.249–0.396) · slower | 0.349 (0.313–0.432) · slower |
| preact 10.28.2 | update | 328.09 | 223.25 | 54.64 | 19.92 | 0.245 (0.217–0.300) · slower | 0.089 (0.082–0.097) · slower |
| preact 10.28.2 | move | 534.59 | 390.43 | 124.18 | 30.13 | 0.318 (0.274–0.364) · slower | 0.077 (0.068–0.099) · slower |
| preact 10.28.2 | filter | 307.95 | 214.06 | 69.10 | 20.78 | 0.323 (0.260–0.382) · slower | 0.097 (0.076–0.108) · slower |
| preact 10.28.2 | restore | 503.19 | 335.16 | 100.97 | 25.23 | 0.301 (0.263–0.407) · slower | 0.075 (0.061–0.089) · slower |
| vue 3.0.0 | load | 276.49 | 206.08 | 79.24 | 109.56 | 0.384 (0.342–0.464) · slower | 0.532 (0.501–0.565) · slower |
| vue 3.0.0 | update | 173.86 | 107.19 | 47.44 | 13.85 | 0.443 (0.363–0.489) · slower | 0.129 (0.099–0.153) · slower |
| vue 3.0.0 | move | 194.77 | 116.83 | 42.36 | 19.40 | 0.363 (0.322–0.400) · slower | 0.166 (0.137–0.207) · slower |
| vue 3.0.0 | filter | 126.87 | 85.87 | 32.04 | 17.91 | 0.373 (0.346–0.453) · slower | 0.209 (0.188–0.244) · slower |
| vue 3.0.0 | restore | 225.34 | 137.56 | 50.18 | 17.37 | 0.365 (0.319–0.420) · slower | 0.126 (0.110–0.165) · slower |
| svelte 5.63.0 | load | 356.97 | 324.04 | 102.85 | 146.79 | 0.317 (0.270–0.378) · slower | 0.453 (0.397–0.536) · slower |
| svelte 5.63.0 | update | 54.44 | 40.13 | 15.27 | 11.85 | 0.381 (0.321–0.459) · slower | 0.295 (0.247–0.353) · slower |
| svelte 5.63.0 | move | 31.06 | 36.30 | 11.54 | 19.20 | 0.318 (0.237–0.358) · slower | 0.529 (0.440–0.584) · slower |
| svelte 5.63.0 | filter | 32.41 | 33.46 | 11.86 | 14.92 | 0.354 (0.316–0.415) · slower | 0.446 (0.387–0.562) · slower |
| svelte 5.63.0 | restore | 150.92 | 156.48 | 35.07 | 24.60 | 0.224 (0.192–0.274) · slower | 0.157 (0.129–0.191) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
