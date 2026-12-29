# Framework rendering in Crowser 0.3.1-dev.16

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 414.25 | 148.97 | 145.47 | 0.360 (0.296–0.425) · slower | 0.351 (0.295–0.426) · slower |
| react 18.3.1 | update | 398.86 | 237.49 | 96.93 | 25.03 | 0.408 (0.335–0.461) · slower | 0.105 (0.094–0.115) · slower |
| react 18.3.1 | move | 491.55 | 264.45 | 105.88 | 35.78 | 0.400 (0.312–0.443) · slower | 0.135 (0.104–0.151) · slower |
| react 18.3.1 | filter | 234.59 | 162.37 | 42.69 | 20.68 | 0.263 (0.218–0.329) · slower | 0.127 (0.105–0.154) · slower |
| react 18.3.1 | restore | 420.65 | 285.83 | 72.45 | 23.60 | 0.253 (0.244–0.341) · slower | 0.083 (0.073–0.095) · slower |
| preact 10.28.2 | load | 481.00 | 294.17 | 90.32 | 107.17 | 0.307 (0.272–0.326) · slower | 0.364 (0.321–0.420) · slower |
| preact 10.28.2 | update | 328.09 | 186.27 | 51.72 | 17.86 | 0.278 (0.243–0.305) · slower | 0.096 (0.085–0.104) · slower |
| preact 10.28.2 | move | 534.59 | 312.66 | 115.51 | 30.65 | 0.369 (0.311–0.427) · slower | 0.098 (0.068–0.114) · slower |
| preact 10.28.2 | filter | 307.95 | 199.61 | 58.30 | 17.89 | 0.292 (0.264–0.348) · slower | 0.090 (0.081–0.111) · slower |
| preact 10.28.2 | restore | 503.19 | 300.67 | 89.06 | 21.87 | 0.296 (0.266–0.348) · slower | 0.073 (0.065–0.082) · slower |
| vue 3.0.0 | load | 276.49 | 189.77 | 83.13 | 113.28 | 0.438 (0.405–0.493) · slower | 0.597 (0.546–0.688) · slower |
| vue 3.0.0 | update | 173.86 | 102.77 | 43.61 | 14.71 | 0.424 (0.355–0.493) · slower | 0.143 (0.117–0.157) · slower |
| vue 3.0.0 | move | 194.77 | 108.40 | 44.00 | 23.90 | 0.406 (0.337–0.476) · slower | 0.220 (0.176–0.266) · slower |
| vue 3.0.0 | filter | 126.87 | 83.99 | 30.84 | 18.00 | 0.367 (0.300–0.408) · slower | 0.214 (0.185–0.235) · slower |
| vue 3.0.0 | restore | 225.34 | 137.20 | 47.45 | 16.76 | 0.346 (0.313–0.408) · slower | 0.122 (0.112–0.138) · slower |
| svelte 5.63.0 | load | 356.97 | 323.08 | 105.46 | 144.50 | 0.326 (0.295–0.378) · slower | 0.447 (0.420–0.518) · slower |
| svelte 5.63.0 | update | 54.44 | 34.37 | 15.71 | 11.63 | 0.457 (0.338–0.546) · slower | 0.338 (0.274–0.401) · slower |
| svelte 5.63.0 | move | 31.06 | 28.14 | 13.59 | 19.32 | 0.483 (0.375–0.558) · slower | 0.687 (0.543–0.754) · slower |
| svelte 5.63.0 | filter | 32.41 | 27.09 | 13.02 | 16.15 | 0.480 (0.377–0.639) · slower | 0.596 (0.473–0.747) · slower |
| svelte 5.63.0 | restore | 150.92 | 129.76 | 35.86 | 25.72 | 0.276 (0.242–0.300) · slower | 0.198 (0.142–0.217) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
