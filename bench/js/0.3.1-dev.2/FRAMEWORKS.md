# Framework rendering in Crowser 0.3.1-dev.2

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 478.73 | 134.34 | 142.49 | 0.281 (0.254–0.308) · slower | 0.298 (0.277–0.327) · slower |
| react 18.3.1 | update | 398.86 | 279.21 | 80.42 | 24.29 | 0.288 (0.229–0.339) · slower | 0.087 (0.073–0.095) · slower |
| react 18.3.1 | move | 491.55 | 319.12 | 88.66 | 32.92 | 0.278 (0.203–0.371) · slower | 0.103 (0.083–0.124) · slower |
| react 18.3.1 | filter | 234.59 | 173.87 | 37.56 | 20.49 | 0.216 (0.187–0.263) · slower | 0.118 (0.095–0.142) · slower |
| react 18.3.1 | restore | 420.65 | 303.22 | 65.45 | 22.22 | 0.216 (0.198–0.241) · slower | 0.073 (0.067–0.079) · slower |
| preact 10.28.2 | load | 481.00 | 324.84 | 83.23 | 104.53 | 0.256 (0.237–0.305) · slower | 0.322 (0.296–0.363) · slower |
| preact 10.28.2 | update | 328.09 | 229.76 | 46.44 | 18.26 | 0.202 (0.189–0.231) · slower | 0.079 (0.076–0.085) · slower |
| preact 10.28.2 | move | 534.59 | 401.24 | 107.34 | 33.10 | 0.268 (0.251–0.304) · slower | 0.082 (0.054–0.095) · slower |
| preact 10.28.2 | filter | 307.95 | 218.73 | 52.02 | 20.00 | 0.238 (0.215–0.284) · slower | 0.091 (0.073–0.105) · slower |
| preact 10.28.2 | restore | 503.19 | 346.60 | 83.38 | 21.12 | 0.241 (0.216–0.266) · slower | 0.061 (0.053–0.067) · slower |
| vue 3.0.0 | load | 276.49 | 210.21 | 77.25 | 104.47 | 0.368 (0.315–0.462) · slower | 0.497 (0.427–0.560) · slower |
| vue 3.0.0 | update | 173.86 | 123.94 | 44.33 | 13.89 | 0.358 (0.323–0.400) · slower | 0.112 (0.103–0.128) · slower |
| vue 3.0.0 | move | 194.77 | 125.25 | 42.77 | 18.49 | 0.341 (0.307–0.414) · slower | 0.148 (0.131–0.200) · slower |
| vue 3.0.0 | filter | 126.87 | 86.33 | 29.00 | 17.65 | 0.336 (0.303–0.366) · slower | 0.204 (0.186–0.222) · slower |
| vue 3.0.0 | restore | 225.34 | 163.75 | 41.72 | 16.46 | 0.255 (0.235–0.299) · slower | 0.101 (0.087–0.123) · slower |
| svelte 5.63.0 | load | 356.97 | 308.89 | 87.38 | 132.38 | 0.283 (0.262–0.299) · slower | 0.429 (0.397–0.462) · slower |
| svelte 5.63.0 | update | 54.44 | 59.63 | 11.85 | 9.67 | 0.199 (0.177–0.265) · slower | 0.162 (0.141–0.189) · slower |
| svelte 5.63.0 | move | 31.06 | 30.96 | 9.97 | 15.40 | 0.322 (0.266–0.395) · slower | 0.497 (0.416–0.622) · slower |
| svelte 5.63.0 | filter | 32.41 | 30.00 | 10.47 | 15.24 | 0.349 (0.249–0.418) · slower | 0.508 (0.449–0.572) · slower |
| svelte 5.63.0 | restore | 150.92 | 132.51 | 28.06 | 22.49 | 0.212 (0.193–0.262) · slower | 0.170 (0.149–0.191) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
