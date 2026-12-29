# Framework rendering in Crowser 0.3.1-dev.5

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 475.88 | 168.49 | 158.26 | 0.354 (0.294–0.379) · slower | 0.333 (0.270–0.375) · slower |
| react 18.3.1 | update | 398.86 | 323.41 | 109.85 | 25.57 | 0.340 (0.272–0.438) · slower | 0.079 (0.074–0.093) · slower |
| react 18.3.1 | move | 491.55 | 331.67 | 116.38 | 36.59 | 0.351 (0.242–0.406) · slower | 0.110 (0.078–0.123) · slower |
| react 18.3.1 | filter | 234.59 | 178.65 | 50.87 | 22.01 | 0.285 (0.212–0.342) · slower | 0.123 (0.103–0.137) · slower |
| react 18.3.1 | restore | 420.65 | 374.78 | 86.11 | 24.93 | 0.230 (0.190–0.311) · slower | 0.067 (0.055–0.085) · slower |
| preact 10.28.2 | load | 481.00 | 338.13 | 90.25 | 105.32 | 0.267 (0.233–0.359) · slower | 0.311 (0.293–0.341) · slower |
| preact 10.28.2 | update | 328.09 | 219.55 | 49.43 | 16.87 | 0.225 (0.198–0.289) · slower | 0.077 (0.067–0.089) · slower |
| preact 10.28.2 | move | 534.59 | 392.95 | 112.13 | 30.77 | 0.285 (0.236–0.313) · slower | 0.078 (0.062–0.099) · slower |
| preact 10.28.2 | filter | 307.95 | 213.46 | 54.67 | 20.14 | 0.256 (0.218–0.327) · slower | 0.094 (0.079–0.117) · slower |
| preact 10.28.2 | restore | 503.19 | 355.29 | 85.22 | 21.08 | 0.240 (0.216–0.283) · slower | 0.059 (0.052–0.067) · slower |
| vue 3.0.0 | load | 276.49 | 200.26 | 84.77 | 102.71 | 0.423 (0.371–0.474) · slower | 0.513 (0.463–0.614) · slower |
| vue 3.0.0 | update | 173.86 | 104.31 | 49.53 | 13.47 | 0.475 (0.398–0.509) · slower | 0.129 (0.111–0.134) · slower |
| vue 3.0.0 | move | 194.77 | 116.46 | 47.40 | 20.27 | 0.407 (0.314–0.444) · slower | 0.174 (0.134–0.211) · slower |
| vue 3.0.0 | filter | 126.87 | 89.48 | 30.77 | 18.59 | 0.344 (0.323–0.459) · slower | 0.208 (0.181–0.238) · slower |
| vue 3.0.0 | restore | 225.34 | 164.67 | 45.21 | 17.94 | 0.275 (0.243–0.335) · slower | 0.109 (0.091–0.125) · slower |
| svelte 5.63.0 | load | 356.97 | 294.30 | 94.91 | 126.78 | 0.322 (0.276–0.360) · slower | 0.431 (0.398–0.456) · slower |
| svelte 5.63.0 | update | 54.44 | 33.72 | 13.59 | 10.78 | 0.403 (0.343–0.456) · slower | 0.320 (0.256–0.375) · slower |
| svelte 5.63.0 | move | 31.06 | 30.19 | 10.15 | 16.05 | 0.336 (0.278–0.397) · slower | 0.532 (0.411–0.664) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.69 | 11.24 | 15.01 | 0.392 (0.305–0.480) · slower | 0.523 (0.457–0.599) · slower |
| svelte 5.63.0 | restore | 150.92 | 121.65 | 29.58 | 21.90 | 0.243 (0.226–0.256) · slower | 0.180 (0.162–0.200) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
