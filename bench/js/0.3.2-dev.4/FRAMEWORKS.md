# Framework rendering in Crowser 0.3.2-dev.4

Each application renders 1,000 keyed records. The same row fields, order, active classes and geometry are checked after each change. Each number below is a median in milliseconds, including the local DevTools round trip. Lower is faster.

| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| react 18.3.1 | load | 545.67 | 384.75 | 128.38 | 141.31 | 0.334 (0.300–0.388) · slower | 0.367 (0.325–0.420) · slower |
| react 18.3.1 | update | 398.86 | 224.95 | 98.10 | 25.21 | 0.436 (0.374–0.481) · slower | 0.112 (0.093–0.122) · slower |
| react 18.3.1 | move | 491.55 | 299.12 | 96.84 | 29.56 | 0.324 (0.295–0.409) · slower | 0.099 (0.096–0.122) · slower |
| react 18.3.1 | filter | 234.59 | 152.43 | 40.00 | 19.18 | 0.262 (0.226–0.337) · slower | 0.126 (0.108–0.149) · slower |
| react 18.3.1 | restore | 420.65 | 256.20 | 75.06 | 22.67 | 0.293 (0.258–0.371) · slower | 0.088 (0.082–0.098) · slower |
| preact 10.28.2 | load | 481.00 | 286.42 | 85.73 | 103.40 | 0.299 (0.276–0.359) · slower | 0.361 (0.338–0.403) · slower |
| preact 10.28.2 | update | 328.09 | 197.59 | 51.08 | 17.54 | 0.259 (0.221–0.335) · slower | 0.089 (0.077–0.112) · slower |
| preact 10.28.2 | move | 534.59 | 311.01 | 115.58 | 27.36 | 0.372 (0.320–0.445) · slower | 0.088 (0.069–0.111) · slower |
| preact 10.28.2 | filter | 307.95 | 192.40 | 61.90 | 18.76 | 0.322 (0.289–0.354) · slower | 0.098 (0.087–0.116) · slower |
| preact 10.28.2 | restore | 503.19 | 299.68 | 90.77 | 23.27 | 0.303 (0.266–0.348) · slower | 0.078 (0.062–0.084) · slower |
| vue 3.0.0 | load | 276.49 | 175.73 | 77.39 | 106.77 | 0.440 (0.406–0.509) · slower | 0.608 (0.535–0.660) · slower |
| vue 3.0.0 | update | 173.86 | 108.73 | 47.40 | 13.91 | 0.436 (0.371–0.524) · slower | 0.128 (0.109–0.149) · slower |
| vue 3.0.0 | move | 194.77 | 130.34 | 44.54 | 21.74 | 0.342 (0.299–0.377) · slower | 0.167 (0.145–0.193) · slower |
| vue 3.0.0 | filter | 126.87 | 89.30 | 34.11 | 19.13 | 0.382 (0.342–0.462) · slower | 0.214 (0.189–0.252) · slower |
| vue 3.0.0 | restore | 225.34 | 127.51 | 49.92 | 17.45 | 0.392 (0.338–0.444) · slower | 0.137 (0.118–0.145) · slower |
| svelte 5.63.0 | load | 356.97 | 267.47 | 96.18 | 135.90 | 0.360 (0.330–0.390) · slower | 0.508 (0.444–0.530) · slower |
| svelte 5.63.0 | update | 54.44 | 29.33 | 13.64 | 11.19 | 0.465 (0.416–0.554) · slower | 0.382 (0.338–0.436) · slower |
| svelte 5.63.0 | move | 31.06 | 24.43 | 10.20 | 16.04 | 0.417 (0.295–0.550) · slower | 0.657 (0.512–0.726) · slower |
| svelte 5.63.0 | filter | 32.41 | 25.72 | 11.77 | 16.33 | 0.458 (0.390–0.596) · slower | 0.635 (0.526–0.811) · slower |
| svelte 5.63.0 | restore | 150.92 | 113.88 | 33.45 | 22.19 | 0.294 (0.237–0.317) · slower | 0.195 (0.165–0.227) · slower |

| Reference | Crowser faster | Slower | Unclear | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

## Method

The trial used 12 measured rounds per framework after one warmup on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with Node v24.24.0. Each round has a new context, a navigation and four updates. The load includes local script transfer, execution, initial rendering and geometry. Each update measures a framework commit through synchronous geometry. Checks of all row data are outside the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use 2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.

The release column, when present, comes from the separate original run on the same machine. These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.

[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · [Driver](../frameworks.mjs) · [Report checker](../framework_report.py)
