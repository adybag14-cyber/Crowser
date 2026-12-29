# Framework rendering in Crowser 0.3.2-dev.5

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 352.79 | 129.98 | 141.51 | 0.368 (0.320–0.401) · slower | 0.401 (0.377–0.423) · slower |
| react 18.3.1 | update | 398.86 | 209.13 | 84.36 | 21.53 | 0.403 (0.341–0.479) · slower | 0.103 (0.088–0.117) · slower |
| react 18.3.1 | move | 491.55 | 238.05 | 93.57 | 32.06 | 0.393 (0.312–0.424) · slower | 0.135 (0.094–0.158) · slower |
| react 18.3.1 | filter | 234.59 | 158.12 | 44.99 | 17.61 | 0.285 (0.254–0.333) · slower | 0.111 (0.097–0.130) · slower |
| react 18.3.1 | restore | 420.65 | 262.86 | 79.95 | 20.39 | 0.304 (0.251–0.318) · slower | 0.078 (0.069–0.083) · slower |
| preact 10.28.2 | load | 481.00 | 283.95 | 84.11 | 110.74 | 0.296 (0.270–0.348) · slower | 0.390 (0.362–0.438) · slower |
| preact 10.28.2 | update | 328.09 | 184.40 | 49.26 | 19.23 | 0.267 (0.232–0.323) · slower | 0.104 (0.095–0.125) · slower |
| preact 10.28.2 | move | 534.59 | 313.26 | 104.49 | 27.68 | 0.334 (0.268–0.380) · slower | 0.088 (0.070–0.132) · slower |
| preact 10.28.2 | filter | 307.95 | 186.46 | 52.46 | 20.21 | 0.281 (0.253–0.328) · slower | 0.108 (0.096–0.122) · slower |
| preact 10.28.2 | restore | 503.19 | 295.76 | 95.48 | 22.47 | 0.323 (0.284–0.369) · slower | 0.076 (0.070–0.098) · slower |
| vue 3.0.0 | load | 276.49 | 182.59 | 73.60 | 112.16 | 0.403 (0.368–0.496) · slower | 0.614 (0.562–0.673) · slower |
| vue 3.0.0 | update | 173.86 | 102.98 | 41.50 | 13.49 | 0.403 (0.359–0.473) · slower | 0.131 (0.115–0.152) · slower |
| vue 3.0.0 | move | 194.77 | 116.51 | 42.76 | 23.21 | 0.367 (0.340–0.409) · slower | 0.199 (0.174–0.231) · slower |
| vue 3.0.0 | filter | 126.87 | 86.33 | 29.80 | 19.51 | 0.345 (0.319–0.435) · slower | 0.226 (0.204–0.276) · slower |
| vue 3.0.0 | restore | 225.34 | 140.71 | 45.74 | 18.10 | 0.325 (0.270–0.424) · slower | 0.129 (0.116–0.155) · slower |
| svelte 5.63.0 | load | 356.97 | 274.25 | 101.90 | 136.40 | 0.372 (0.316–0.410) · slower | 0.497 (0.454–0.539) · slower |
| svelte 5.63.0 | update | 54.44 | 32.22 | 16.35 | 12.72 | 0.507 (0.379–0.589) · slower | 0.395 (0.280–0.461) · slower |
| svelte 5.63.0 | move | 31.06 | 25.55 | 12.35 | 16.10 | 0.483 (0.410–0.545) · slower | 0.630 (0.524–0.700) · slower |
| svelte 5.63.0 | filter | 32.41 | 22.66 | 12.62 | 17.07 | 0.557 (0.423–0.629) · slower | 0.754 (0.651–0.805) · slower |
| svelte 5.63.0 | restore | 150.92 | 126.64 | 27.65 | 23.48 | 0.218 (0.203–0.242) · slower | 0.185 (0.164–0.211) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
