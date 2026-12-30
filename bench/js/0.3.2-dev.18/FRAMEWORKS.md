# Framework rendering in Crowser 0.3.2-dev.18

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 381.88 | 142.39 | 144.44 | 0.373 (0.331–0.421) · slower | 0.378 (0.353–0.411) · slower |
| react 18.3.1 | update | 398.86 | 239.10 | 94.18 | 23.25 | 0.394 (0.331–0.428) · slower | 0.097 (0.085–0.106) · slower |
| react 18.3.1 | move | 491.55 | 295.87 | 92.91 | 30.03 | 0.314 (0.252–0.371) · slower | 0.101 (0.089–0.129) · slower |
| react 18.3.1 | filter | 234.59 | 164.23 | 44.68 | 19.25 | 0.272 (0.211–0.306) · slower | 0.117 (0.104–0.133) · slower |
| react 18.3.1 | restore | 420.65 | 277.14 | 72.68 | 21.34 | 0.262 (0.234–0.300) · slower | 0.077 (0.068–0.085) · slower |
| preact 10.28.2 | load | 481.00 | 276.77 | 92.16 | 106.06 | 0.333 (0.286–0.358) · slower | 0.383 (0.351–0.402) · slower |
| preact 10.28.2 | update | 328.09 | 195.89 | 50.03 | 17.62 | 0.255 (0.230–0.317) · slower | 0.090 (0.080–0.104) · slower |
| preact 10.28.2 | move | 534.59 | 321.45 | 102.63 | 29.27 | 0.319 (0.263–0.378) · slower | 0.091 (0.074–0.112) · slower |
| preact 10.28.2 | filter | 307.95 | 185.31 | 55.79 | 18.05 | 0.301 (0.278–0.354) · slower | 0.097 (0.088–0.117) · slower |
| preact 10.28.2 | restore | 503.19 | 311.28 | 94.75 | 21.60 | 0.304 (0.289–0.337) · slower | 0.069 (0.061–0.079) · slower |
| vue 3.0.0 | load | 276.49 | 179.02 | 84.33 | 108.03 | 0.471 (0.346–0.522) · slower | 0.603 (0.463–0.657) · slower |
| vue 3.0.0 | update | 173.86 | 108.12 | 45.90 | 13.75 | 0.425 (0.387–0.484) · slower | 0.127 (0.111–0.141) · slower |
| vue 3.0.0 | move | 194.77 | 130.68 | 50.54 | 23.22 | 0.387 (0.322–0.427) · slower | 0.178 (0.147–0.205) · slower |
| vue 3.0.0 | filter | 126.87 | 100.16 | 37.22 | 19.30 | 0.372 (0.308–0.442) · slower | 0.193 (0.176–0.220) · slower |
| vue 3.0.0 | restore | 225.34 | 152.33 | 58.89 | 17.71 | 0.387 (0.279–0.482) · slower | 0.116 (0.104–0.145) · slower |
| svelte 5.63.0 | load | 356.97 | 267.00 | 93.96 | 136.33 | 0.352 (0.312–0.371) · slower | 0.511 (0.455–0.525) · slower |
| svelte 5.63.0 | update | 54.44 | 31.40 | 13.49 | 10.78 | 0.430 (0.375–0.487) · slower | 0.343 (0.309–0.382) · slower |
| svelte 5.63.0 | move | 31.06 | 28.63 | 10.81 | 17.07 | 0.378 (0.290–0.508) · slower | 0.596 (0.442–0.762) · slower |
| svelte 5.63.0 | filter | 32.41 | 28.11 | 11.53 | 15.82 | 0.410 (0.316–0.542) · slower | 0.563 (0.503–0.640) · slower |
| svelte 5.63.0 | restore | 150.92 | 134.15 | 31.42 | 21.40 | 0.234 (0.191–0.258) · slower | 0.159 (0.140–0.181) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
