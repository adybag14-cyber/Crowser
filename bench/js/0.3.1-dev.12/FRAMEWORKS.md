# Framework rendering in Crowser 0.3.1-dev.12

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 400.77 | 145.48 | 146.55 | 0.363 (0.336–0.394) · slower | 0.366 (0.325–0.406) · slower |
| react 18.3.1 | update | 398.86 | 235.36 | 97.07 | 26.40 | 0.412 (0.336–0.469) · slower | 0.112 (0.098–0.127) · slower |
| react 18.3.1 | move | 491.55 | 279.12 | 88.35 | 34.67 | 0.317 (0.270–0.413) · slower | 0.124 (0.089–0.161) · slower |
| react 18.3.1 | filter | 234.59 | 151.46 | 39.55 | 21.66 | 0.261 (0.242–0.308) · slower | 0.143 (0.119–0.160) · slower |
| react 18.3.1 | restore | 420.65 | 269.91 | 74.39 | 24.30 | 0.276 (0.244–0.304) · slower | 0.090 (0.071–0.098) · slower |
| preact 10.28.2 | load | 481.00 | 318.81 | 99.09 | 112.52 | 0.311 (0.264–0.376) · slower | 0.353 (0.303–0.393) · slower |
| preact 10.28.2 | update | 328.09 | 192.40 | 56.84 | 19.69 | 0.295 (0.242–0.389) · slower | 0.102 (0.084–0.117) · slower |
| preact 10.28.2 | move | 534.59 | 327.66 | 122.55 | 31.69 | 0.374 (0.333–0.479) · slower | 0.097 (0.073–0.115) · slower |
| preact 10.28.2 | filter | 307.95 | 210.41 | 69.51 | 19.25 | 0.330 (0.269–0.410) · slower | 0.091 (0.085–0.108) · slower |
| preact 10.28.2 | restore | 503.19 | 294.61 | 100.52 | 23.16 | 0.341 (0.301–0.394) · slower | 0.079 (0.064–0.093) · slower |
| vue 3.0.0 | load | 276.49 | 200.32 | 91.59 | 107.98 | 0.457 (0.382–0.549) · slower | 0.539 (0.460–0.631) · slower |
| vue 3.0.0 | update | 173.86 | 108.25 | 50.06 | 13.24 | 0.462 (0.439–0.545) · slower | 0.122 (0.110–0.143) · slower |
| vue 3.0.0 | move | 194.77 | 133.57 | 49.82 | 23.94 | 0.373 (0.282–0.440) · slower | 0.179 (0.148–0.213) · slower |
| vue 3.0.0 | filter | 126.87 | 95.26 | 33.62 | 20.60 | 0.353 (0.284–0.448) · slower | 0.216 (0.152–0.293) · slower |
| vue 3.0.0 | restore | 225.34 | 147.36 | 49.16 | 17.93 | 0.334 (0.278–0.405) · slower | 0.122 (0.109–0.155) · slower |
| svelte 5.63.0 | load | 356.97 | 288.35 | 107.29 | 138.49 | 0.372 (0.300–0.424) · slower | 0.480 (0.398–0.529) · slower |
| svelte 5.63.0 | update | 54.44 | 35.05 | 15.00 | 11.17 | 0.428 (0.371–0.475) · slower | 0.319 (0.272–0.361) · slower |
| svelte 5.63.0 | move | 31.06 | 31.77 | 11.12 | 15.93 | 0.350 (0.275–0.435) · slower | 0.501 (0.400–0.721) · slower |
| svelte 5.63.0 | filter | 32.41 | 27.22 | 12.08 | 15.16 | 0.444 (0.264–0.566) · slower | 0.557 (0.452–0.663) · slower |
| svelte 5.63.0 | restore | 150.92 | 143.19 | 35.14 | 23.73 | 0.245 (0.193–0.311) · slower | 0.166 (0.130–0.196) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
