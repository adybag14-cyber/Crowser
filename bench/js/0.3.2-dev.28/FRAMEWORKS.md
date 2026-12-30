# Framework rendering in Crowser 0.3.2-dev.28

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 374.84 | 129.18 | 142.63 | 0.345 (0.294–0.406) · slower | 0.381 (0.334–0.429) · slower |
| react 18.3.1 | update | 398.86 | 216.30 | 77.61 | 24.56 | 0.359 (0.341–0.530) · slower | 0.114 (0.100–0.126) · slower |
| react 18.3.1 | move | 491.55 | 249.11 | 91.55 | 35.51 | 0.368 (0.278–0.511) · slower | 0.143 (0.108–0.169) · slower |
| react 18.3.1 | filter | 234.59 | 149.32 | 40.02 | 20.56 | 0.268 (0.231–0.324) · slower | 0.138 (0.126–0.160) · slower |
| react 18.3.1 | restore | 420.65 | 239.55 | 66.94 | 23.84 | 0.279 (0.242–0.341) · slower | 0.100 (0.082–0.115) · slower |
| preact 10.28.2 | load | 481.00 | 271.10 | 91.92 | 111.64 | 0.339 (0.308–0.404) · slower | 0.412 (0.381–0.453) · slower |
| preact 10.28.2 | update | 328.09 | 174.58 | 53.42 | 17.97 | 0.306 (0.260–0.345) · slower | 0.103 (0.092–0.120) · slower |
| preact 10.28.2 | move | 534.59 | 289.82 | 108.53 | 31.46 | 0.374 (0.333–0.421) · slower | 0.109 (0.077–0.124) · slower |
| preact 10.28.2 | filter | 307.95 | 173.53 | 59.06 | 19.91 | 0.340 (0.313–0.360) · slower | 0.115 (0.101–0.127) · slower |
| preact 10.28.2 | restore | 503.19 | 270.81 | 98.77 | 24.07 | 0.365 (0.306–0.429) · slower | 0.089 (0.078–0.100) · slower |
| vue 3.0.0 | load | 276.49 | 174.15 | 77.45 | 108.92 | 0.445 (0.394–0.483) · slower | 0.625 (0.560–0.703) · slower |
| vue 3.0.0 | update | 173.86 | 97.77 | 43.95 | 14.38 | 0.449 (0.420–0.549) · slower | 0.147 (0.134–0.165) · slower |
| vue 3.0.0 | move | 194.77 | 115.00 | 51.08 | 25.10 | 0.444 (0.356–0.515) · slower | 0.218 (0.167–0.242) · slower |
| vue 3.0.0 | filter | 126.87 | 77.75 | 31.85 | 19.11 | 0.410 (0.363–0.510) · slower | 0.246 (0.231–0.263) · slower |
| vue 3.0.0 | restore | 225.34 | 138.30 | 52.30 | 17.66 | 0.378 (0.313–0.449) · slower | 0.128 (0.109–0.152) · slower |
| svelte 5.63.0 | load | 356.97 | 267.27 | 94.73 | 136.46 | 0.354 (0.304–0.416) · slower | 0.511 (0.440–0.583) · slower |
| svelte 5.63.0 | update | 54.44 | 29.20 | 14.71 | 10.52 | 0.504 (0.406–0.596) · slower | 0.360 (0.288–0.452) · slower |
| svelte 5.63.0 | move | 31.06 | 32.28 | 10.07 | 16.12 | 0.312 (0.251–0.475) · slower | 0.500 (0.338–0.670) · slower |
| svelte 5.63.0 | filter | 32.41 | 24.18 | 12.38 | 16.64 | 0.512 (0.380–0.606) · slower | 0.688 (0.593–0.812) · slower |
| svelte 5.63.0 | restore | 150.92 | 117.96 | 28.91 | 21.45 | 0.245 (0.209–0.293) · slower | 0.182 (0.170–0.204) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
