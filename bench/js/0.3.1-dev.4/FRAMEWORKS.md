# Framework rendering in Crowser 0.3.1-dev.4

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 459.21 | 134.78 | 136.55 | 0.293 (0.267–0.389) · slower | 0.297 (0.279–0.329) · slower |
| react 18.3.1 | update | 398.86 | 322.28 | 83.86 | 23.27 | 0.260 (0.239–0.332) · slower | 0.072 (0.067–0.081) · slower |
| react 18.3.1 | move | 491.55 | 290.07 | 99.37 | 32.82 | 0.343 (0.235–0.383) · slower | 0.113 (0.098–0.125) · slower |
| react 18.3.1 | filter | 234.59 | 181.12 | 46.23 | 18.99 | 0.255 (0.183–0.314) · slower | 0.105 (0.098–0.130) · slower |
| react 18.3.1 | restore | 420.65 | 331.49 | 74.89 | 22.80 | 0.226 (0.181–0.294) · slower | 0.069 (0.056–0.080) · slower |
| preact 10.28.2 | load | 481.00 | 348.60 | 83.58 | 114.81 | 0.240 (0.197–0.279) · slower | 0.329 (0.277–0.380) · slower |
| preact 10.28.2 | update | 328.09 | 247.29 | 45.21 | 20.25 | 0.183 (0.167–0.221) · slower | 0.082 (0.070–0.092) · slower |
| preact 10.28.2 | move | 534.59 | 392.77 | 109.47 | 34.79 | 0.279 (0.224–0.333) · slower | 0.089 (0.062–0.099) · slower |
| preact 10.28.2 | filter | 307.95 | 229.52 | 58.45 | 20.90 | 0.255 (0.210–0.299) · slower | 0.091 (0.076–0.097) · slower |
| preact 10.28.2 | restore | 503.19 | 360.07 | 103.71 | 23.67 | 0.288 (0.247–0.311) · slower | 0.066 (0.056–0.068) · slower |
| vue 3.0.0 | load | 276.49 | 203.09 | 78.67 | 110.54 | 0.387 (0.346–0.436) · slower | 0.544 (0.504–0.578) · slower |
| vue 3.0.0 | update | 173.86 | 110.78 | 47.32 | 13.49 | 0.427 (0.366–0.491) · slower | 0.122 (0.113–0.137) · slower |
| vue 3.0.0 | move | 194.77 | 125.78 | 43.55 | 23.36 | 0.346 (0.313–0.407) · slower | 0.186 (0.148–0.210) · slower |
| vue 3.0.0 | filter | 126.87 | 101.54 | 30.92 | 18.40 | 0.305 (0.272–0.335) · slower | 0.181 (0.158–0.204) · slower |
| vue 3.0.0 | restore | 225.34 | 155.54 | 45.17 | 18.72 | 0.290 (0.256–0.315) · slower | 0.120 (0.101–0.135) · slower |
| svelte 5.63.0 | load | 356.97 | 306.33 | 105.28 | 141.01 | 0.344 (0.297–0.393) · slower | 0.460 (0.422–0.516) · slower |
| svelte 5.63.0 | update | 54.44 | 35.30 | 13.88 | 10.84 | 0.393 (0.322–0.462) · slower | 0.307 (0.258–0.363) · slower |
| svelte 5.63.0 | move | 31.06 | 29.72 | 12.04 | 17.76 | 0.405 (0.356–0.451) · slower | 0.597 (0.481–0.679) · slower |
| svelte 5.63.0 | filter | 32.41 | 27.99 | 11.85 | 14.96 | 0.423 (0.376–0.608) · slower | 0.535 (0.515–0.623) · slower |
| svelte 5.63.0 | restore | 150.92 | 130.23 | 32.03 | 22.12 | 0.246 (0.217–0.283) · slower | 0.170 (0.148–0.193) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
