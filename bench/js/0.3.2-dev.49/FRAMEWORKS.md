# Framework rendering in Crowser 0.3.2-dev.49

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 336.58 | 125.99 | 144.00 | 0.374 (0.342–0.426) · slower | 0.428 (0.399–0.482) · slower |
| react 18.3.1 | update | 398.86 | 178.64 | 84.13 | 27.18 | 0.471 (0.396–0.539) · slower | 0.152 (0.138–0.162) · slower |
| react 18.3.1 | move | 491.55 | 198.49 | 87.99 | 31.61 | 0.443 (0.373–0.552) · slower | 0.159 (0.128–0.198) · slower |
| react 18.3.1 | filter | 234.59 | 103.70 | 42.06 | 19.43 | 0.406 (0.329–0.471) · slower | 0.187 (0.169–0.217) · slower |
| react 18.3.1 | restore | 420.65 | 215.04 | 72.51 | 22.63 | 0.337 (0.309–0.372) · slower | 0.105 (0.090–0.117) · slower |
| preact 10.28.2 | load | 481.00 | 226.32 | 92.66 | 107.08 | 0.409 (0.376–0.458) · slower | 0.473 (0.436–0.519) · slower |
| preact 10.28.2 | update | 328.09 | 146.07 | 54.47 | 16.64 | 0.373 (0.312–0.428) · slower | 0.114 (0.108–0.130) · slower |
| preact 10.28.2 | move | 534.59 | 223.66 | 105.59 | 30.04 | 0.472 (0.396–0.574) · slower | 0.134 (0.106–0.154) · slower |
| preact 10.28.2 | filter | 307.95 | 132.22 | 54.79 | 18.15 | 0.414 (0.356–0.493) · slower | 0.137 (0.123–0.152) · slower |
| preact 10.28.2 | restore | 503.19 | 226.32 | 97.32 | 19.60 | 0.430 (0.369–0.479) · slower | 0.087 (0.072–0.101) · slower |
| vue 3.0.0 | load | 276.49 | 181.50 | 81.61 | 116.19 | 0.450 (0.362–0.525) · slower | 0.640 (0.545–0.733) · slower |
| vue 3.0.0 | update | 173.86 | 83.86 | 41.25 | 13.91 | 0.492 (0.409–0.564) · slower | 0.166 (0.120–0.200) · slower |
| vue 3.0.0 | move | 194.77 | 102.13 | 44.38 | 23.37 | 0.435 (0.385–0.495) · slower | 0.229 (0.171–0.294) · slower |
| vue 3.0.0 | filter | 126.87 | 63.67 | 32.93 | 19.96 | 0.517 (0.411–0.610) · slower | 0.313 (0.246–0.343) · slower |
| vue 3.0.0 | restore | 225.34 | 122.37 | 49.95 | 17.38 | 0.408 (0.374–0.446) · slower | 0.142 (0.119–0.168) · slower |
| svelte 5.63.0 | load | 356.97 | 265.38 | 92.38 | 127.12 | 0.348 (0.322–0.407) · slower | 0.479 (0.453–0.536) · slower |
| svelte 5.63.0 | update | 54.44 | 21.05 | 12.94 | 10.89 | 0.615 (0.521–0.848) · slower | 0.517 (0.433–0.670) · slower |
| svelte 5.63.0 | move | 31.06 | 27.14 | 10.38 | 15.94 | 0.382 (0.326–0.508) · slower | 0.587 (0.466–0.829) · slower |
| svelte 5.63.0 | filter | 32.41 | 22.17 | 11.23 | 15.91 | 0.506 (0.409–0.604) · slower | 0.718 (0.596–0.841) · slower |
| svelte 5.63.0 | restore | 150.92 | 106.59 | 29.66 | 21.99 | 0.278 (0.237–0.315) · slower | 0.206 (0.178–0.270) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
