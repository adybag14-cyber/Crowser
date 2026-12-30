# Framework rendering in Crowser 0.3.2-dev.89

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 305.60 | 131.34 | 144.81 | 0.430 (0.408–0.467) · slower | 0.474 (0.448–0.512) · slower |
| react 18.3.1 | update | 398.86 | 152.39 | 78.80 | 25.28 | 0.517 (0.485–0.636) · slower | 0.166 (0.155–0.194) · slower |
| react 18.3.1 | move | 491.55 | 175.36 | 85.59 | 32.62 | 0.488 (0.396–0.611) · slower | 0.186 (0.144–0.205) · slower |
| react 18.3.1 | filter | 234.59 | 111.72 | 40.19 | 19.69 | 0.360 (0.295–0.414) · slower | 0.176 (0.149–0.205) · slower |
| react 18.3.1 | restore | 420.65 | 225.09 | 70.44 | 21.25 | 0.313 (0.271–0.350) · slower | 0.094 (0.081–0.115) · slower |
| preact 10.28.2 | load | 481.00 | 236.95 | 94.78 | 109.88 | 0.400 (0.352–0.449) · slower | 0.464 (0.419–0.504) · slower |
| preact 10.28.2 | update | 328.09 | 130.69 | 58.02 | 18.16 | 0.444 (0.378–0.481) · slower | 0.139 (0.117–0.154) · slower |
| preact 10.28.2 | move | 534.59 | 231.60 | 109.12 | 31.76 | 0.471 (0.388–0.590) · slower | 0.137 (0.090–0.165) · slower |
| preact 10.28.2 | filter | 307.95 | 129.17 | 61.66 | 20.15 | 0.477 (0.400–0.556) · slower | 0.156 (0.130–0.180) · slower |
| preact 10.28.2 | restore | 503.19 | 238.30 | 99.62 | 23.44 | 0.418 (0.348–0.459) · slower | 0.098 (0.080–0.109) · slower |
| vue 3.0.0 | load | 276.49 | 182.55 | 88.53 | 107.56 | 0.485 (0.393–0.568) · slower | 0.589 (0.537–0.645) · slower |
| vue 3.0.0 | update | 173.86 | 85.43 | 41.76 | 13.83 | 0.489 (0.461–0.590) · slower | 0.162 (0.147–0.185) · slower |
| vue 3.0.0 | move | 194.77 | 94.90 | 44.40 | 22.76 | 0.468 (0.395–0.549) · slower | 0.240 (0.191–0.275) · slower |
| vue 3.0.0 | filter | 126.87 | 70.28 | 31.60 | 19.21 | 0.450 (0.402–0.533) · slower | 0.273 (0.250–0.314) · slower |
| vue 3.0.0 | restore | 225.34 | 115.97 | 47.74 | 17.82 | 0.412 (0.370–0.475) · slower | 0.154 (0.135–0.169) · slower |
| svelte 5.63.0 | load | 356.97 | 284.46 | 102.49 | 146.02 | 0.360 (0.342–0.424) · slower | 0.513 (0.469–0.589) · slower |
| svelte 5.63.0 | update | 54.44 | 19.24 | 15.30 | 11.43 | 0.795 (0.643–0.931) · slower | 0.594 (0.509–0.720) · slower |
| svelte 5.63.0 | move | 31.06 | 30.37 | 11.93 | 17.43 | 0.393 (0.322–0.452) · slower | 0.574 (0.517–0.675) · slower |
| svelte 5.63.0 | filter | 32.41 | 23.80 | 12.54 | 17.63 | 0.527 (0.475–0.762) · slower | 0.741 (0.647–0.880) · slower |
| svelte 5.63.0 | restore | 150.92 | 124.00 | 33.93 | 23.11 | 0.274 (0.240–0.336) · slower | 0.186 (0.165–0.223) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
