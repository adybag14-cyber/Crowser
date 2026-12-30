# Framework rendering in Crowser 0.3.2-dev.61

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 279.80 | 141.81 | 138.13 | 0.507 (0.419–0.564) · slower | 0.494 (0.409–0.547) · slower |
| react 18.3.1 | update | 398.86 | 154.53 | 91.88 | 23.61 | 0.595 (0.472–0.699) · slower | 0.153 (0.138–0.178) · slower |
| react 18.3.1 | move | 491.55 | 173.95 | 89.80 | 30.90 | 0.516 (0.443–0.597) · slower | 0.178 (0.147–0.199) · slower |
| react 18.3.1 | filter | 234.59 | 92.01 | 38.47 | 20.10 | 0.418 (0.369–0.473) · slower | 0.218 (0.192–0.244) · slower |
| react 18.3.1 | restore | 420.65 | 200.38 | 69.17 | 22.47 | 0.345 (0.314–0.400) · slower | 0.112 (0.106–0.132) · slower |
| preact 10.28.2 | load | 481.00 | 247.04 | 103.74 | 113.15 | 0.420 (0.363–0.491) · slower | 0.458 (0.419–0.545) · slower |
| preact 10.28.2 | update | 328.09 | 135.95 | 55.47 | 21.75 | 0.408 (0.350–0.489) · slower | 0.160 (0.119–0.187) · slower |
| preact 10.28.2 | move | 534.59 | 232.51 | 117.07 | 32.83 | 0.503 (0.426–0.561) · slower | 0.141 (0.112–0.158) · slower |
| preact 10.28.2 | filter | 307.95 | 135.93 | 56.59 | 20.53 | 0.416 (0.348–0.480) · slower | 0.151 (0.126–0.168) · slower |
| preact 10.28.2 | restore | 503.19 | 225.83 | 86.66 | 26.52 | 0.384 (0.333–0.452) · slower | 0.117 (0.101–0.130) · slower |
| vue 3.0.0 | load | 276.49 | 176.12 | 94.79 | 122.64 | 0.538 (0.485–0.650) · slower | 0.696 (0.629–0.850) · slower |
| vue 3.0.0 | update | 173.86 | 92.37 | 56.97 | 14.72 | 0.617 (0.559–0.665) · slower | 0.159 (0.152–0.173) · slower |
| vue 3.0.0 | move | 194.77 | 113.96 | 53.45 | 22.72 | 0.469 (0.411–0.523) · slower | 0.199 (0.174–0.233) · slower |
| vue 3.0.0 | filter | 126.87 | 82.41 | 38.28 | 19.20 | 0.465 (0.387–0.589) · slower | 0.233 (0.221–0.334) · slower |
| vue 3.0.0 | restore | 225.34 | 130.35 | 57.54 | 22.68 | 0.441 (0.341–0.511) · slower | 0.174 (0.137–0.187) · slower |
| svelte 5.63.0 | load | 356.97 | 302.21 | 129.66 | 157.18 | 0.429 (0.380–0.464) · slower | 0.520 (0.469–0.554) · slower |
| svelte 5.63.0 | update | 54.44 | 22.48 | 19.26 | 10.74 | 0.857 (0.752–1.025) · unclear | 0.478 (0.408–0.554) · slower |
| svelte 5.63.0 | move | 31.06 | 30.12 | 14.63 | 19.62 | 0.486 (0.387–0.566) · slower | 0.652 (0.526–0.797) · slower |
| svelte 5.63.0 | filter | 32.41 | 23.80 | 15.78 | 17.77 | 0.663 (0.582–0.697) · slower | 0.747 (0.644–0.801) · slower |
| svelte 5.63.0 | restore | 150.92 | 109.87 | 41.99 | 27.05 | 0.382 (0.347–0.425) · slower | 0.246 (0.225–0.266) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 19 | 1 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
