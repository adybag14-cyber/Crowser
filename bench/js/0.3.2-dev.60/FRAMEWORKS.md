# Framework rendering in Crowser 0.3.2-dev.60

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 353.18 | 156.66 | 155.65 | 0.444 (0.399–0.475) · slower | 0.441 (0.395–0.471) · slower |
| react 18.3.1 | update | 398.86 | 181.77 | 99.10 | 24.81 | 0.545 (0.530–0.613) · slower | 0.137 (0.114–0.163) · slower |
| react 18.3.1 | move | 491.55 | 229.37 | 86.34 | 36.07 | 0.376 (0.322–0.592) · slower | 0.157 (0.133–0.192) · slower |
| react 18.3.1 | filter | 234.59 | 117.62 | 44.20 | 20.35 | 0.376 (0.320–0.481) · slower | 0.173 (0.148–0.209) · slower |
| react 18.3.1 | restore | 420.65 | 239.58 | 84.96 | 23.48 | 0.355 (0.296–0.427) · slower | 0.098 (0.088–0.121) · slower |
| preact 10.28.2 | load | 481.00 | 295.70 | 122.01 | 117.73 | 0.413 (0.376–0.450) · slower | 0.398 (0.379–0.444) · slower |
| preact 10.28.2 | update | 328.09 | 185.03 | 69.41 | 20.43 | 0.375 (0.360–0.415) · slower | 0.110 (0.102–0.120) · slower |
| preact 10.28.2 | move | 534.59 | 275.93 | 158.69 | 35.06 | 0.575 (0.451–0.654) · slower | 0.127 (0.096–0.157) · slower |
| preact 10.28.2 | filter | 307.95 | 180.36 | 79.45 | 22.42 | 0.441 (0.419–0.494) · slower | 0.124 (0.117–0.131) · slower |
| preact 10.28.2 | restore | 503.19 | 294.49 | 129.35 | 25.54 | 0.439 (0.394–0.492) · slower | 0.087 (0.081–0.098) · slower |
| vue 3.0.0 | load | 276.49 | 186.76 | 88.71 | 117.80 | 0.475 (0.381–0.570) · slower | 0.631 (0.551–0.722) · slower |
| vue 3.0.0 | update | 173.86 | 93.65 | 47.05 | 14.80 | 0.502 (0.437–0.621) · slower | 0.158 (0.135–0.185) · slower |
| vue 3.0.0 | move | 194.77 | 129.31 | 50.84 | 23.14 | 0.393 (0.339–0.512) · slower | 0.179 (0.164–0.208) · slower |
| vue 3.0.0 | filter | 126.87 | 75.11 | 33.99 | 19.80 | 0.453 (0.341–0.597) · slower | 0.264 (0.211–0.331) · slower |
| vue 3.0.0 | restore | 225.34 | 133.43 | 54.60 | 18.55 | 0.409 (0.324–0.508) · slower | 0.139 (0.122–0.162) · slower |
| svelte 5.63.0 | load | 356.97 | 268.47 | 95.19 | 136.49 | 0.355 (0.304–0.432) · slower | 0.508 (0.425–0.561) · slower |
| svelte 5.63.0 | update | 54.44 | 20.70 | 14.47 | 9.51 | 0.699 (0.573–0.851) · slower | 0.460 (0.386–0.575) · slower |
| svelte 5.63.0 | move | 31.06 | 30.42 | 11.30 | 17.71 | 0.372 (0.280–0.458) · slower | 0.582 (0.448–0.702) · slower |
| svelte 5.63.0 | filter | 32.41 | 21.15 | 11.82 | 15.27 | 0.559 (0.425–0.626) · slower | 0.722 (0.589–0.853) · slower |
| svelte 5.63.0 | restore | 150.92 | 104.66 | 31.17 | 23.82 | 0.298 (0.259–0.393) · slower | 0.228 (0.190–0.286) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
