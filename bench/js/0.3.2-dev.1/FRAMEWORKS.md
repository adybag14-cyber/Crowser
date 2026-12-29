# Framework rendering in Crowser 0.3.2-dev.1

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 463.37 | 141.21 | 157.57 | 0.305 (0.270–0.365) · slower | 0.340 (0.312–0.389) · slower |
| react 18.3.1 | update | 398.86 | 240.55 | 93.03 | 25.61 | 0.387 (0.345–0.494) · slower | 0.106 (0.099–0.120) · slower |
| react 18.3.1 | move | 491.55 | 270.95 | 106.02 | 37.73 | 0.391 (0.232–0.466) · slower | 0.139 (0.114–0.166) · slower |
| react 18.3.1 | filter | 234.59 | 172.37 | 47.85 | 19.72 | 0.278 (0.223–0.314) · slower | 0.114 (0.102–0.133) · slower |
| react 18.3.1 | restore | 420.65 | 290.14 | 86.76 | 23.65 | 0.299 (0.249–0.351) · slower | 0.082 (0.072–0.097) · slower |
| preact 10.28.2 | load | 481.00 | 359.38 | 118.01 | 116.79 | 0.328 (0.310–0.346) · slower | 0.325 (0.307–0.348) · slower |
| preact 10.28.2 | update | 328.09 | 243.01 | 69.62 | 18.85 | 0.287 (0.246–0.323) · slower | 0.078 (0.073–0.094) · slower |
| preact 10.28.2 | move | 534.59 | 399.34 | 155.45 | 35.95 | 0.389 (0.297–0.426) · slower | 0.090 (0.068–0.103) · slower |
| preact 10.28.2 | filter | 307.95 | 250.61 | 81.73 | 22.97 | 0.326 (0.308–0.345) · slower | 0.092 (0.082–0.100) · slower |
| preact 10.28.2 | restore | 503.19 | 421.65 | 124.13 | 27.27 | 0.294 (0.276–0.320) · slower | 0.065 (0.061–0.072) · slower |
| vue 3.0.0 | load | 276.49 | 244.06 | 99.15 | 120.70 | 0.406 (0.327–0.463) · slower | 0.495 (0.466–0.556) · slower |
| vue 3.0.0 | update | 173.86 | 128.87 | 49.90 | 15.09 | 0.387 (0.321–0.512) · slower | 0.117 (0.102–0.134) · slower |
| vue 3.0.0 | move | 194.77 | 142.30 | 54.03 | 24.23 | 0.380 (0.291–0.419) · slower | 0.170 (0.135–0.194) · slower |
| vue 3.0.0 | filter | 126.87 | 109.25 | 41.81 | 20.56 | 0.383 (0.306–0.433) · slower | 0.188 (0.161–0.219) · slower |
| vue 3.0.0 | restore | 225.34 | 162.00 | 58.93 | 21.17 | 0.364 (0.330–0.433) · slower | 0.131 (0.116–0.170) · slower |
| svelte 5.63.0 | load | 356.97 | 312.07 | 102.38 | 143.87 | 0.328 (0.285–0.394) · slower | 0.461 (0.392–0.525) · slower |
| svelte 5.63.0 | update | 54.44 | 33.64 | 16.72 | 11.02 | 0.497 (0.399–0.558) · slower | 0.328 (0.289–0.364) · slower |
| svelte 5.63.0 | move | 31.06 | 29.60 | 13.38 | 17.70 | 0.452 (0.378–0.563) · slower | 0.598 (0.470–0.806) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.72 | 12.31 | 15.24 | 0.429 (0.309–0.487) · slower | 0.531 (0.449–0.714) · slower |
| svelte 5.63.0 | restore | 150.92 | 129.66 | 33.54 | 22.66 | 0.259 (0.191–0.284) · slower | 0.175 (0.132–0.210) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
