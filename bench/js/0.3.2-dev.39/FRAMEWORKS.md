# Framework rendering in Crowser 0.3.2-dev.39

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 316.75 | 123.94 | 136.83 | 0.391 (0.351–0.434) · slower | 0.432 (0.397–0.458) · slower |
| react 18.3.1 | update | 398.86 | 188.46 | 81.54 | 24.61 | 0.433 (0.375–0.497) · slower | 0.131 (0.113–0.151) · slower |
| react 18.3.1 | move | 491.55 | 213.23 | 94.49 | 31.05 | 0.443 (0.340–0.478) · slower | 0.146 (0.122–0.165) · slower |
| react 18.3.1 | filter | 234.59 | 107.14 | 38.82 | 20.16 | 0.362 (0.335–0.450) · slower | 0.188 (0.174–0.200) · slower |
| react 18.3.1 | restore | 420.65 | 221.56 | 72.41 | 21.51 | 0.327 (0.267–0.365) · slower | 0.097 (0.080–0.112) · slower |
| preact 10.28.2 | load | 481.00 | 229.81 | 90.30 | 108.02 | 0.393 (0.347–0.441) · slower | 0.470 (0.434–0.528) · slower |
| preact 10.28.2 | update | 328.09 | 159.14 | 52.54 | 17.56 | 0.330 (0.285–0.386) · slower | 0.110 (0.094–0.128) · slower |
| preact 10.28.2 | move | 534.59 | 252.71 | 119.33 | 29.81 | 0.472 (0.402–0.561) · slower | 0.118 (0.098–0.133) · slower |
| preact 10.28.2 | filter | 307.95 | 168.46 | 62.77 | 18.89 | 0.373 (0.333–0.441) · slower | 0.112 (0.104–0.141) · slower |
| preact 10.28.2 | restore | 503.19 | 245.47 | 98.85 | 21.82 | 0.403 (0.337–0.449) · slower | 0.089 (0.070–0.097) · slower |
| vue 3.0.0 | load | 276.49 | 172.94 | 80.27 | 104.56 | 0.464 (0.397–0.545) · slower | 0.605 (0.557–0.646) · slower |
| vue 3.0.0 | update | 173.86 | 97.87 | 44.42 | 12.81 | 0.454 (0.405–0.568) · slower | 0.131 (0.118–0.166) · slower |
| vue 3.0.0 | move | 194.77 | 101.99 | 41.59 | 21.30 | 0.408 (0.369–0.548) · slower | 0.209 (0.185–0.228) · slower |
| vue 3.0.0 | filter | 126.87 | 77.36 | 30.48 | 18.19 | 0.394 (0.342–0.422) · slower | 0.235 (0.219–0.251) · slower |
| vue 3.0.0 | restore | 225.34 | 133.57 | 44.86 | 16.29 | 0.336 (0.292–0.440) · slower | 0.122 (0.112–0.143) · slower |
| svelte 5.63.0 | load | 356.97 | 266.76 | 98.81 | 126.51 | 0.370 (0.320–0.473) · slower | 0.474 (0.441–0.539) · slower |
| svelte 5.63.0 | update | 54.44 | 26.26 | 14.80 | 10.88 | 0.564 (0.468–0.634) · slower | 0.414 (0.336–0.487) · slower |
| svelte 5.63.0 | move | 31.06 | 29.48 | 11.90 | 15.17 | 0.404 (0.296–0.486) · slower | 0.514 (0.438–0.676) · slower |
| svelte 5.63.0 | filter | 32.41 | 20.98 | 14.61 | 15.67 | 0.696 (0.494–0.774) · slower | 0.747 (0.630–0.866) · slower |
| svelte 5.63.0 | restore | 150.92 | 107.83 | 33.69 | 20.17 | 0.312 (0.254–0.393) · slower | 0.187 (0.167–0.233) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
