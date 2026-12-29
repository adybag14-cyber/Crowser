# Framework rendering in Crowser 0.3.1-dev.6

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 531.05 | 180.55 | 163.97 | 0.340 (0.324–0.365) · slower | 0.309 (0.288–0.330) · slower |
| react 18.3.1 | update | 398.86 | 309.80 | 116.96 | 25.65 | 0.378 (0.323–0.422) · slower | 0.083 (0.074–0.092) · slower |
| react 18.3.1 | move | 491.55 | 368.25 | 128.80 | 36.80 | 0.350 (0.288–0.414) · slower | 0.100 (0.092–0.112) · slower |
| react 18.3.1 | filter | 234.59 | 175.72 | 53.36 | 21.74 | 0.304 (0.290–0.344) · slower | 0.124 (0.118–0.137) · slower |
| react 18.3.1 | restore | 420.65 | 358.07 | 98.16 | 25.94 | 0.274 (0.250–0.307) · slower | 0.072 (0.069–0.077) · slower |
| preact 10.28.2 | load | 481.00 | 309.61 | 102.52 | 116.20 | 0.331 (0.253–0.380) · slower | 0.375 (0.334–0.412) · slower |
| preact 10.28.2 | update | 328.09 | 201.88 | 57.71 | 19.78 | 0.286 (0.216–0.371) · slower | 0.098 (0.084–0.110) · slower |
| preact 10.28.2 | move | 534.59 | 344.26 | 113.31 | 31.54 | 0.329 (0.260–0.419) · slower | 0.092 (0.063–0.111) · slower |
| preact 10.28.2 | filter | 307.95 | 220.65 | 55.65 | 19.39 | 0.252 (0.216–0.296) · slower | 0.088 (0.073–0.101) · slower |
| preact 10.28.2 | restore | 503.19 | 373.09 | 90.64 | 26.48 | 0.243 (0.203–0.282) · slower | 0.071 (0.057–0.082) · slower |
| vue 3.0.0 | load | 276.49 | 203.98 | 83.27 | 111.96 | 0.408 (0.344–0.475) · slower | 0.549 (0.464–0.627) · slower |
| vue 3.0.0 | update | 173.86 | 110.32 | 51.54 | 14.65 | 0.467 (0.416–0.532) · slower | 0.133 (0.112–0.152) · slower |
| vue 3.0.0 | move | 194.77 | 117.20 | 48.93 | 23.48 | 0.418 (0.368–0.502) · slower | 0.200 (0.159–0.235) · slower |
| vue 3.0.0 | filter | 126.87 | 89.64 | 34.07 | 19.05 | 0.380 (0.305–0.481) · slower | 0.213 (0.184–0.281) · slower |
| vue 3.0.0 | restore | 225.34 | 139.37 | 54.08 | 20.02 | 0.388 (0.308–0.433) · slower | 0.144 (0.130–0.159) · slower |
| svelte 5.63.0 | load | 356.97 | 311.13 | 113.41 | 150.62 | 0.364 (0.331–0.396) · slower | 0.484 (0.448–0.523) · slower |
| svelte 5.63.0 | update | 54.44 | 33.71 | 17.04 | 13.16 | 0.505 (0.367–0.571) · slower | 0.390 (0.294–0.427) · slower |
| svelte 5.63.0 | move | 31.06 | 35.02 | 13.63 | 17.83 | 0.389 (0.261–0.432) · slower | 0.509 (0.424–0.556) · slower |
| svelte 5.63.0 | filter | 32.41 | 31.44 | 14.68 | 18.21 | 0.467 (0.390–0.538) · slower | 0.579 (0.440–0.732) · slower |
| svelte 5.63.0 | restore | 150.92 | 157.56 | 36.84 | 24.71 | 0.234 (0.211–0.295) · slower | 0.157 (0.139–0.199) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
