# Framework rendering in Crowser 0.3.0

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 119.72 | 139.20 | 0.219 (0.198–0.248) · slower | 0.255 (0.231–0.271) · slower |
| react 18.3.1 | update | 398.86 | 80.79 | 22.80 | 0.203 (0.186–0.233) · slower | 0.057 (0.054–0.065) · slower |
| react 18.3.1 | move | 491.55 | 84.41 | 30.67 | 0.172 (0.151–0.220) · slower | 0.062 (0.057–0.075) · slower |
| react 18.3.1 | filter | 234.59 | 36.13 | 20.61 | 0.154 (0.132–0.189) · slower | 0.088 (0.075–0.103) · slower |
| react 18.3.1 | restore | 420.65 | 67.86 | 23.01 | 0.161 (0.145–0.178) · slower | 0.055 (0.049–0.062) · slower |
| preact 10.28.2 | load | 481.00 | 85.99 | 96.58 | 0.179 (0.163–0.211) · slower | 0.201 (0.186–0.230) · slower |
| preact 10.28.2 | update | 328.09 | 52.27 | 18.08 | 0.159 (0.139–0.182) · slower | 0.055 (0.046–0.061) · slower |
| preact 10.28.2 | move | 534.59 | 114.26 | 26.80 | 0.214 (0.187–0.231) · slower | 0.050 (0.036–0.074) · slower |
| preact 10.28.2 | filter | 307.95 | 54.90 | 18.95 | 0.178 (0.159–0.211) · slower | 0.062 (0.054–0.069) · slower |
| preact 10.28.2 | restore | 503.19 | 83.60 | 21.17 | 0.166 (0.155–0.185) · slower | 0.042 (0.032–0.051) · slower |
| vue 3.0.0 | load | 276.49 | 71.95 | 101.62 | 0.260 (0.228–0.334) · slower | 0.368 (0.318–0.417) · slower |
| vue 3.0.0 | update | 173.86 | 42.35 | 14.01 | 0.244 (0.213–0.266) · slower | 0.081 (0.070–0.084) · slower |
| vue 3.0.0 | move | 194.77 | 40.69 | 21.78 | 0.209 (0.181–0.252) · slower | 0.112 (0.092–0.145) · slower |
| vue 3.0.0 | filter | 126.87 | 27.96 | 18.81 | 0.220 (0.201–0.254) · slower | 0.148 (0.134–0.167) · slower |
| vue 3.0.0 | restore | 225.34 | 41.63 | 18.98 | 0.185 (0.162–0.211) · slower | 0.084 (0.070–0.095) · slower |
| svelte 5.63.0 | load | 356.97 | 97.08 | 126.26 | 0.272 (0.244–0.293) · slower | 0.354 (0.332–0.389) · slower |
| svelte 5.63.0 | update | 54.44 | 13.01 | 10.84 | 0.239 (0.172–0.261) · slower | 0.199 (0.150–0.238) · slower |
| svelte 5.63.0 | move | 31.06 | 10.79 | 13.57 | 0.347 (0.264–0.377) · slower | 0.437 (0.379–0.524) · slower |
| svelte 5.63.0 | filter | 32.41 | 11.66 | 15.37 | 0.360 (0.260–0.417) · slower | 0.474 (0.351–0.541) · slower |
| svelte 5.63.0 | restore | 150.92 | 29.45 | 21.43 | 0.195 (0.153–0.231) · slower | 0.142 (0.110–0.150) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
