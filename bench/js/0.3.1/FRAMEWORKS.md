# Framework rendering in Crowser 0.3.1

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 502.17 | 174.22 | 157.39 | 0.347 (0.317–0.386) · slower | 0.313 (0.295–0.351) · slower |
| react 18.3.1 | update | 398.86 | 292.68 | 114.76 | 26.73 | 0.392 (0.333–0.417) · slower | 0.091 (0.083–0.098) · slower |
| react 18.3.1 | move | 491.55 | 335.67 | 113.82 | 37.63 | 0.339 (0.293–0.406) · slower | 0.112 (0.097–0.142) · slower |
| react 18.3.1 | filter | 234.59 | 189.47 | 52.50 | 22.83 | 0.277 (0.252–0.294) · slower | 0.121 (0.108–0.138) · slower |
| react 18.3.1 | restore | 420.65 | 341.13 | 94.16 | 27.39 | 0.276 (0.230–0.317) · slower | 0.080 (0.070–0.098) · slower |
| preact 10.28.2 | load | 481.00 | 305.28 | 110.08 | 112.65 | 0.361 (0.312–0.402) · slower | 0.369 (0.324–0.415) · slower |
| preact 10.28.2 | update | 328.09 | 220.73 | 63.93 | 18.77 | 0.290 (0.257–0.320) · slower | 0.085 (0.080–0.097) · slower |
| preact 10.28.2 | move | 534.59 | 327.51 | 112.50 | 31.12 | 0.344 (0.297–0.478) · slower | 0.095 (0.074–0.118) · slower |
| preact 10.28.2 | filter | 307.95 | 227.33 | 56.80 | 20.73 | 0.250 (0.225–0.315) · slower | 0.091 (0.085–0.103) · slower |
| preact 10.28.2 | restore | 503.19 | 374.11 | 109.56 | 23.19 | 0.293 (0.216–0.365) · slower | 0.062 (0.052–0.075) · slower |
| vue 3.0.0 | load | 276.49 | 209.48 | 85.66 | 108.39 | 0.409 (0.372–0.500) · slower | 0.517 (0.475–0.653) · slower |
| vue 3.0.0 | update | 173.86 | 97.77 | 43.15 | 14.61 | 0.441 (0.381–0.499) · slower | 0.149 (0.121–0.168) · slower |
| vue 3.0.0 | move | 194.77 | 116.43 | 42.03 | 21.39 | 0.361 (0.324–0.389) · slower | 0.184 (0.163–0.215) · slower |
| vue 3.0.0 | filter | 126.87 | 90.21 | 29.81 | 17.97 | 0.330 (0.277–0.391) · slower | 0.199 (0.174–0.228) · slower |
| vue 3.0.0 | restore | 225.34 | 134.09 | 46.56 | 16.23 | 0.347 (0.320–0.389) · slower | 0.121 (0.110–0.152) · slower |
| svelte 5.63.0 | load | 356.97 | 293.49 | 114.55 | 141.57 | 0.390 (0.342–0.439) · slower | 0.482 (0.419–0.534) · slower |
| svelte 5.63.0 | update | 54.44 | 38.47 | 15.86 | 12.24 | 0.412 (0.350–0.549) · slower | 0.318 (0.275–0.419) · slower |
| svelte 5.63.0 | move | 31.06 | 32.81 | 13.59 | 17.64 | 0.414 (0.385–0.512) · slower | 0.538 (0.526–0.629) · slower |
| svelte 5.63.0 | filter | 32.41 | 26.37 | 12.67 | 16.43 | 0.481 (0.352–0.622) · slower | 0.623 (0.485–0.757) · slower |
| svelte 5.63.0 | restore | 150.92 | 139.05 | 37.70 | 22.04 | 0.271 (0.209–0.297) · slower | 0.159 (0.134–0.178) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
