# Framework rendering in Crowser 0.3.1-dev.9

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 389.77 | 135.12 | 148.23 | 0.347 (0.327–0.369) · slower | 0.380 (0.346–0.391) · slower |
| react 18.3.1 | update | 398.86 | 226.79 | 94.97 | 24.70 | 0.419 (0.354–0.459) · slower | 0.109 (0.097–0.118) · slower |
| react 18.3.1 | move | 491.55 | 266.92 | 96.04 | 37.77 | 0.360 (0.256–0.402) · slower | 0.142 (0.112–0.145) · slower |
| react 18.3.1 | filter | 234.59 | 147.75 | 38.83 | 20.77 | 0.263 (0.223–0.336) · slower | 0.141 (0.128–0.174) · slower |
| react 18.3.1 | restore | 420.65 | 267.37 | 75.54 | 23.39 | 0.283 (0.244–0.327) · slower | 0.087 (0.075–0.098) · slower |
| preact 10.28.2 | load | 481.00 | 301.70 | 89.31 | 113.43 | 0.296 (0.273–0.344) · slower | 0.376 (0.340–0.425) · slower |
| preact 10.28.2 | update | 328.09 | 177.20 | 56.25 | 19.67 | 0.317 (0.255–0.337) · slower | 0.111 (0.085–0.123) · slower |
| preact 10.28.2 | move | 534.59 | 309.30 | 117.22 | 33.27 | 0.379 (0.327–0.428) · slower | 0.108 (0.084–0.122) · slower |
| preact 10.28.2 | filter | 307.95 | 188.23 | 55.52 | 21.06 | 0.295 (0.266–0.316) · slower | 0.112 (0.096–0.121) · slower |
| preact 10.28.2 | restore | 503.19 | 296.48 | 94.63 | 21.40 | 0.319 (0.269–0.371) · slower | 0.072 (0.065–0.086) · slower |
| vue 3.0.0 | load | 276.49 | 212.72 | 76.17 | 117.01 | 0.358 (0.332–0.423) · slower | 0.550 (0.475–0.617) · slower |
| vue 3.0.0 | update | 173.86 | 96.68 | 45.07 | 14.93 | 0.466 (0.416–0.550) · slower | 0.154 (0.127–0.178) · slower |
| vue 3.0.0 | move | 194.77 | 125.86 | 44.43 | 23.20 | 0.353 (0.305–0.436) · slower | 0.184 (0.156–0.254) · slower |
| vue 3.0.0 | filter | 126.87 | 83.09 | 34.24 | 20.07 | 0.412 (0.337–0.494) · slower | 0.242 (0.200–0.311) · slower |
| vue 3.0.0 | restore | 225.34 | 138.34 | 51.72 | 19.53 | 0.374 (0.304–0.406) · slower | 0.141 (0.113–0.155) · slower |
| svelte 5.63.0 | load | 356.97 | 318.90 | 99.43 | 139.74 | 0.312 (0.266–0.372) · slower | 0.438 (0.400–0.541) · slower |
| svelte 5.63.0 | update | 54.44 | 33.84 | 13.76 | 11.07 | 0.407 (0.322–0.482) · slower | 0.327 (0.295–0.400) · slower |
| svelte 5.63.0 | move | 31.06 | 35.13 | 10.68 | 17.43 | 0.304 (0.252–0.396) · slower | 0.496 (0.390–0.550) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.31 | 12.19 | 16.64 | 0.430 (0.310–0.563) · slower | 0.588 (0.502–0.638) · slower |
| svelte 5.63.0 | restore | 150.92 | 138.08 | 32.83 | 21.11 | 0.238 (0.201–0.290) · slower | 0.153 (0.134–0.195) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
