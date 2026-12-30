# Framework rendering in Crowser 0.3.2-dev.43

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 327.80 | 131.09 | 144.88 | 0.400 (0.349–0.432) · slower | 0.442 (0.375–0.490) · slower |
| react 18.3.1 | update | 398.86 | 206.70 | 90.85 | 24.07 | 0.440 (0.357–0.536) · slower | 0.116 (0.109–0.134) · slower |
| react 18.3.1 | move | 491.55 | 217.86 | 89.94 | 34.57 | 0.413 (0.367–0.501) · slower | 0.159 (0.147–0.184) · slower |
| react 18.3.1 | filter | 234.59 | 101.35 | 42.37 | 20.21 | 0.418 (0.351–0.519) · slower | 0.199 (0.172–0.224) · slower |
| react 18.3.1 | restore | 420.65 | 226.89 | 66.18 | 20.14 | 0.292 (0.263–0.378) · slower | 0.089 (0.081–0.106) · slower |
| preact 10.28.2 | load | 481.00 | 202.94 | 91.12 | 109.35 | 0.449 (0.393–0.476) · slower | 0.539 (0.472–0.566) · slower |
| preact 10.28.2 | update | 328.09 | 151.32 | 48.96 | 19.01 | 0.324 (0.287–0.401) · slower | 0.126 (0.110–0.150) · slower |
| preact 10.28.2 | move | 534.59 | 251.83 | 102.63 | 32.52 | 0.408 (0.373–0.487) · slower | 0.129 (0.113–0.150) · slower |
| preact 10.28.2 | filter | 307.95 | 138.03 | 54.05 | 19.64 | 0.392 (0.358–0.493) · slower | 0.142 (0.124–0.157) · slower |
| preact 10.28.2 | restore | 503.19 | 232.62 | 85.58 | 22.96 | 0.368 (0.351–0.396) · slower | 0.099 (0.090–0.105) · slower |
| vue 3.0.0 | load | 276.49 | 173.30 | 81.44 | 113.22 | 0.470 (0.402–0.521) · slower | 0.653 (0.580–0.710) · slower |
| vue 3.0.0 | update | 173.86 | 92.69 | 42.92 | 14.69 | 0.463 (0.403–0.555) · slower | 0.159 (0.132–0.188) · slower |
| vue 3.0.0 | move | 194.77 | 115.39 | 42.89 | 22.13 | 0.372 (0.350–0.429) · slower | 0.192 (0.157–0.231) · slower |
| vue 3.0.0 | filter | 126.87 | 73.41 | 30.46 | 19.12 | 0.415 (0.352–0.541) · slower | 0.260 (0.227–0.305) · slower |
| vue 3.0.0 | restore | 225.34 | 119.42 | 48.88 | 18.68 | 0.409 (0.367–0.489) · slower | 0.156 (0.143–0.166) · slower |
| svelte 5.63.0 | load | 356.97 | 258.54 | 101.02 | 127.47 | 0.391 (0.337–0.428) · slower | 0.493 (0.460–0.570) · slower |
| svelte 5.63.0 | update | 54.44 | 19.88 | 13.89 | 9.94 | 0.699 (0.587–0.803) · slower | 0.500 (0.421–0.587) · slower |
| svelte 5.63.0 | move | 31.06 | 24.84 | 11.70 | 16.46 | 0.471 (0.385–0.571) · slower | 0.663 (0.540–0.729) · slower |
| svelte 5.63.0 | filter | 32.41 | 21.43 | 11.19 | 15.02 | 0.522 (0.440–0.623) · slower | 0.701 (0.638–0.832) · slower |
| svelte 5.63.0 | restore | 150.92 | 91.94 | 27.38 | 20.49 | 0.298 (0.277–0.334) · slower | 0.223 (0.202–0.291) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
