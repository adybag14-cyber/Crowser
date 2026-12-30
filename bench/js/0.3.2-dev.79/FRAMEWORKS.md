# Framework rendering in Crowser 0.3.2-dev.79

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 386.98 | 157.43 | 156.94 | 0.407 (0.365–0.489) · slower | 0.406 (0.357–0.487) · slower |
| react 18.3.1 | update | 398.86 | 193.73 | 107.07 | 25.96 | 0.553 (0.499–0.682) · slower | 0.134 (0.125–0.167) · slower |
| react 18.3.1 | move | 491.55 | 225.09 | 96.17 | 34.11 | 0.427 (0.389–0.554) · slower | 0.152 (0.120–0.177) · slower |
| react 18.3.1 | filter | 234.59 | 126.89 | 51.71 | 20.75 | 0.407 (0.367–0.492) · slower | 0.164 (0.149–0.193) · slower |
| react 18.3.1 | restore | 420.65 | 255.54 | 97.24 | 24.53 | 0.381 (0.317–0.422) · slower | 0.096 (0.085–0.113) · slower |
| preact 10.28.2 | load | 481.00 | 244.03 | 115.96 | 106.52 | 0.475 (0.380–0.531) · slower | 0.437 (0.408–0.483) · slower |
| preact 10.28.2 | update | 328.09 | 156.69 | 58.45 | 19.19 | 0.373 (0.302–0.426) · slower | 0.122 (0.106–0.148) · slower |
| preact 10.28.2 | move | 534.59 | 241.14 | 131.73 | 29.23 | 0.546 (0.487–0.655) · slower | 0.121 (0.107–0.152) · slower |
| preact 10.28.2 | filter | 307.95 | 145.43 | 65.16 | 20.15 | 0.448 (0.401–0.513) · slower | 0.139 (0.115–0.164) · slower |
| preact 10.28.2 | restore | 503.19 | 224.83 | 104.71 | 23.08 | 0.466 (0.356–0.522) · slower | 0.103 (0.079–0.120) · slower |
| vue 3.0.0 | load | 276.49 | 178.09 | 86.77 | 118.47 | 0.487 (0.408–0.529) · slower | 0.665 (0.562–0.724) · slower |
| vue 3.0.0 | update | 173.86 | 86.32 | 50.07 | 15.38 | 0.580 (0.446–0.685) · slower | 0.178 (0.148–0.201) · slower |
| vue 3.0.0 | move | 194.77 | 111.04 | 48.14 | 24.68 | 0.434 (0.376–0.502) · slower | 0.222 (0.189–0.262) · slower |
| vue 3.0.0 | filter | 126.87 | 70.11 | 40.73 | 20.50 | 0.581 (0.446–0.649) · slower | 0.292 (0.240–0.326) · slower |
| vue 3.0.0 | restore | 225.34 | 134.38 | 56.63 | 19.29 | 0.421 (0.381–0.479) · slower | 0.144 (0.121–0.171) · slower |
| svelte 5.63.0 | load | 356.97 | 278.46 | 103.35 | 142.21 | 0.371 (0.330–0.443) · slower | 0.511 (0.458–0.556) · slower |
| svelte 5.63.0 | update | 54.44 | 21.41 | 15.93 | 11.43 | 0.744 (0.553–0.913) · slower | 0.534 (0.394–0.640) · slower |
| svelte 5.63.0 | move | 31.06 | 32.47 | 11.93 | 18.49 | 0.367 (0.269–0.501) · slower | 0.569 (0.507–0.730) · slower |
| svelte 5.63.0 | filter | 32.41 | 25.88 | 11.92 | 17.09 | 0.461 (0.423–0.533) · slower | 0.660 (0.599–0.753) · slower |
| svelte 5.63.0 | restore | 150.92 | 115.28 | 34.16 | 23.66 | 0.296 (0.270–0.374) · slower | 0.205 (0.197–0.269) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
