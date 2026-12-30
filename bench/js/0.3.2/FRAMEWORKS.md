# Framework rendering in Crowser 0.3.2

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 335.56 | 141.93 | 147.49 | 0.423 (0.367–0.498) · slower | 0.440 (0.403–0.506) · slower |
| react 18.3.1 | update | 398.86 | 155.55 | 92.19 | 26.23 | 0.593 (0.526–0.674) · slower | 0.169 (0.156–0.189) · slower |
| react 18.3.1 | move | 491.55 | 200.31 | 90.76 | 31.99 | 0.453 (0.313–0.608) · slower | 0.160 (0.126–0.230) · slower |
| react 18.3.1 | filter | 234.59 | 131.98 | 44.03 | 20.46 | 0.334 (0.297–0.370) · slower | 0.155 (0.141–0.177) · slower |
| react 18.3.1 | restore | 420.65 | 226.61 | 77.56 | 22.64 | 0.342 (0.305–0.398) · slower | 0.100 (0.084–0.114) · slower |
| preact 10.28.2 | load | 481.00 | 236.51 | 94.92 | 107.51 | 0.401 (0.344–0.455) · slower | 0.455 (0.410–0.522) · slower |
| preact 10.28.2 | update | 328.09 | 125.01 | 49.72 | 19.12 | 0.398 (0.355–0.466) · slower | 0.153 (0.137–0.169) · slower |
| preact 10.28.2 | move | 534.59 | 219.73 | 109.43 | 33.35 | 0.498 (0.445–0.602) · slower | 0.152 (0.107–0.176) · slower |
| preact 10.28.2 | filter | 307.95 | 132.82 | 56.04 | 19.98 | 0.422 (0.387–0.483) · slower | 0.150 (0.138–0.167) · slower |
| preact 10.28.2 | restore | 503.19 | 224.90 | 87.58 | 21.60 | 0.389 (0.361–0.445) · slower | 0.096 (0.088–0.108) · slower |
| vue 3.0.0 | load | 276.49 | 204.50 | 95.27 | 120.82 | 0.466 (0.443–0.511) · slower | 0.591 (0.543–0.652) · slower |
| vue 3.0.0 | update | 173.86 | 101.56 | 53.94 | 15.16 | 0.531 (0.470–0.592) · slower | 0.149 (0.125–0.159) · slower |
| vue 3.0.0 | move | 194.77 | 114.29 | 53.35 | 22.93 | 0.467 (0.450–0.499) · slower | 0.201 (0.176–0.248) · slower |
| vue 3.0.0 | filter | 126.87 | 79.73 | 39.20 | 20.14 | 0.492 (0.452–0.506) · slower | 0.253 (0.228–0.270) · slower |
| vue 3.0.0 | restore | 225.34 | 128.39 | 59.04 | 19.43 | 0.460 (0.408–0.491) · slower | 0.151 (0.139–0.174) · slower |
| svelte 5.63.0 | load | 356.97 | 290.13 | 117.75 | 135.84 | 0.406 (0.363–0.447) · slower | 0.468 (0.444–0.539) · slower |
| svelte 5.63.0 | update | 54.44 | 21.63 | 15.55 | 11.09 | 0.719 (0.566–0.968) · slower | 0.513 (0.426–0.645) · slower |
| svelte 5.63.0 | move | 31.06 | 25.91 | 14.33 | 16.38 | 0.553 (0.398–0.703) · slower | 0.632 (0.547–0.742) · slower |
| svelte 5.63.0 | filter | 32.41 | 24.86 | 13.34 | 15.89 | 0.537 (0.474–0.613) · slower | 0.639 (0.564–0.768) · slower |
| svelte 5.63.0 | restore | 150.92 | 136.69 | 31.84 | 22.88 | 0.233 (0.210–0.271) · slower | 0.167 (0.152–0.192) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
