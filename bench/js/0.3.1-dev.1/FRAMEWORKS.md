# Framework rendering in Crowser 0.3.1-dev.1

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 591.87 | 147.18 | 139.65 | 0.249 (0.207–0.269) · slower | 0.236 (0.199–0.247) · slower |
| react 18.3.1 | update | 398.86 | 418.18 | 111.01 | 24.10 | 0.265 (0.237–0.284) · slower | 0.058 (0.052–0.064) · slower |
| react 18.3.1 | move | 491.55 | 486.19 | 112.48 | 33.21 | 0.231 (0.155–0.271) · slower | 0.068 (0.058–0.087) · slower |
| react 18.3.1 | filter | 234.59 | 259.17 | 50.10 | 19.45 | 0.193 (0.152–0.215) · slower | 0.075 (0.070–0.097) · slower |
| react 18.3.1 | restore | 420.65 | 445.17 | 80.10 | 22.64 | 0.180 (0.157–0.226) · slower | 0.051 (0.046–0.061) · slower |
| preact 10.28.2 | load | 481.00 | 428.78 | 92.69 | 103.02 | 0.216 (0.192–0.264) · slower | 0.240 (0.219–0.278) · slower |
| preact 10.28.2 | update | 328.09 | 376.88 | 54.20 | 18.86 | 0.144 (0.126–0.166) · slower | 0.050 (0.043–0.054) · slower |
| preact 10.28.2 | move | 534.59 | 556.14 | 118.72 | 29.33 | 0.213 (0.154–0.258) · slower | 0.053 (0.047–0.070) · slower |
| preact 10.28.2 | filter | 307.95 | 316.43 | 55.34 | 20.22 | 0.175 (0.156–0.188) · slower | 0.064 (0.053–0.069) · slower |
| preact 10.28.2 | restore | 503.19 | 515.23 | 89.81 | 21.58 | 0.174 (0.154–0.191) · slower | 0.042 (0.036–0.049) · slower |
| vue 3.0.0 | load | 276.49 | 265.86 | 82.51 | 116.29 | 0.310 (0.270–0.339) · slower | 0.437 (0.376–0.461) · slower |
| vue 3.0.0 | update | 173.86 | 187.78 | 44.95 | 13.74 | 0.239 (0.192–0.298) · slower | 0.073 (0.063–0.087) · slower |
| vue 3.0.0 | move | 194.77 | 190.98 | 47.09 | 21.58 | 0.247 (0.195–0.304) · slower | 0.113 (0.088–0.142) · slower |
| vue 3.0.0 | filter | 126.87 | 135.99 | 32.44 | 18.47 | 0.239 (0.210–0.292) · slower | 0.136 (0.125–0.157) · slower |
| vue 3.0.0 | restore | 225.34 | 222.48 | 48.65 | 16.26 | 0.219 (0.162–0.254) · slower | 0.073 (0.063–0.095) · slower |
| svelte 5.63.0 | load | 356.97 | 361.54 | 101.86 | 131.23 | 0.282 (0.247–0.339) · slower | 0.363 (0.339–0.399) · slower |
| svelte 5.63.0 | update | 54.44 | 58.48 | 15.18 | 10.76 | 0.260 (0.228–0.273) · slower | 0.184 (0.156–0.202) · slower |
| svelte 5.63.0 | move | 31.06 | 38.46 | 11.59 | 20.42 | 0.301 (0.280–0.368) · slower | 0.531 (0.340–0.581) · slower |
| svelte 5.63.0 | filter | 32.41 | 29.56 | 11.47 | 15.86 | 0.388 (0.327–0.513) · slower | 0.536 (0.479–0.642) · slower |
| svelte 5.63.0 | restore | 150.92 | 167.61 | 32.82 | 22.29 | 0.196 (0.179–0.212) · slower | 0.133 (0.120–0.174) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
