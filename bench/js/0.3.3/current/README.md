# Crowser 0.3.3 with Blood 0.1.14 and Chrome 151

These timings use isolated Linux processes and the same local fixtures. Chrome is the local headless shell. The public Chrome 159 WPT report has no timing role. Ratios above 1 favor Crowser. The verdict requires the full paired 95% bootstrap interval to lie on one side of 1.

## 48 rounds per interaction

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 10.990 | 9.251 | 16.433 | 0.842 (0.755–0.920) · slower | 1.495 (1.372–1.629) · faster |
| Parse and lay out a 1,000-row template | 5.833 | 6.845 | 14.751 | 1.173 (0.938–1.337) · unclear | 2.529 (2.204–2.814) · faster |
| Update 100 of 1,000 live rows | 3.308 | 3.468 | 5.405 | 1.049 (0.925–1.196) · unclear | 1.634 (1.453–2.043) · faster |
| Select and read 500 matching rows | 1.669 | 1.455 | 2.639 | 0.872 (0.793–0.975) · slower | 1.582 (1.474–1.747) · faster |
| Dispatch 1,000 bubbling events | 7.421 | 7.476 | 5.991 | 1.007 (0.851–1.210) · unclear | 0.807 (0.697–0.938) · slower |
| Restyle and measure 1,000 rows | 3.085 | 2.944 | 10.511 | 0.954 (0.821–1.234) · unclear | 3.407 (3.006–3.993) · faster |
| Parse and aggregate 10,000 objects | 4.899 | 14.235 | 5.057 | 2.906 (2.536–3.458) · faster | 1.032 (0.856–1.247) · unclear |
| Build, filter and sort 10,000 records | 4.618 | 10.469 | 6.269 | 2.267 (2.005–2.582) · faster | 1.358 (1.144–1.496) · faster |
| Repaint and capture 300 tiles | 8.566 | 9.577 | 46.618 | 1.118 (0.962–1.290) · unclear | 5.442 (5.048–6.016) · faster |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 2 | 2 | 5 | 0 |
| Chrome | 7 | 1 | 1 | 0 |

## Measured time by framework

We added the durations within each round and took the median of those totals. The first table covers load, update, move, filter and restore. The second omits the initial load. Both exclude validation, setup and resets. Each interval resamples paired rounds. These summaries use the same 20 operations as the detailed results below.

### All five operations

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 696.131 | 371.999 | 262.905 | 0.534 (0.454–0.651) · slower | 0.378 (0.314–0.409) · slower |
| Preact | 693.874 | 475.636 | 229.820 | 0.685 (0.627–0.799) · slower | 0.331 (0.313–0.349) · slower |
| Vue | 377.680 | 264.341 | 204.467 | 0.700 (0.644–0.795) · slower | 0.541 (0.489–0.607) · slower |
| Svelte | 372.840 | 182.380 | 222.921 | 0.489 (0.457–0.556) · slower | 0.598 (0.546–0.649) · slower |

### After load

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 408.938 | 260.723 | 109.034 | 0.638 (0.521–0.746) · slower | 0.267 (0.218–0.315) · slower |
| Preact | 469.350 | 360.587 | 107.756 | 0.768 (0.713–0.957) · slower | 0.230 (0.196–0.250) · slower |
| Vue | 209.357 | 184.189 | 84.342 | 0.880 (0.806–1.012) · unclear | 0.403 (0.350–0.438) · slower |
| Svelte | 112.050 | 79.247 | 73.223 | 0.707 (0.622–0.822) · slower | 0.653 (0.536–0.769) · slower |

## 12 rounds per framework

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| react load | 303.753 | 119.685 | 153.314 | 0.394 (0.344–0.432) · slower | 0.505 (0.443–0.550) · slower |
| react update | 87.353 | 64.003 | 24.856 | 0.733 (0.565–0.942) · slower | 0.285 (0.203–0.336) · slower |
| react move | 141.172 | 83.213 | 34.631 | 0.589 (0.462–0.696) · slower | 0.245 (0.178–0.342) · slower |
| react filter | 59.646 | 47.854 | 23.016 | 0.802 (0.558–0.988) · slower | 0.386 (0.297–0.476) · slower |
| react restore | 118.039 | 78.309 | 25.725 | 0.663 (0.566–0.757) · slower | 0.218 (0.180–0.254) · slower |
| preact load | 211.425 | 99.814 | 125.937 | 0.472 (0.432–0.505) · slower | 0.596 (0.549–0.620) · slower |
| preact update | 90.374 | 57.514 | 21.558 | 0.636 (0.569–0.699) · slower | 0.239 (0.219–0.262) · slower |
| preact move | 103.606 | 125.381 | 33.586 | 1.210 (1.041–1.554) · faster | 0.324 (0.237–0.398) · slower |
| preact filter | 74.697 | 75.269 | 21.020 | 1.008 (0.811–1.105) · unclear | 0.281 (0.240–0.326) · slower |
| preact restore | 199.025 | 117.247 | 25.620 | 0.589 (0.527–0.674) · slower | 0.129 (0.110–0.147) · slower |
| vue load | 166.932 | 87.192 | 124.994 | 0.522 (0.495–0.567) · slower | 0.749 (0.654–0.856) · slower |
| vue update | 58.404 | 51.826 | 14.672 | 0.887 (0.851–1.059) · unclear | 0.251 (0.218–0.320) · slower |
| vue move | 47.586 | 52.549 | 23.364 | 1.104 (1.000–1.253) · unclear | 0.491 (0.422–0.669) · slower |
| vue filter | 41.040 | 34.489 | 20.811 | 0.840 (0.755–1.006) · unclear | 0.507 (0.444–0.595) · slower |
| vue restore | 65.802 | 51.142 | 20.830 | 0.777 (0.740–0.953) · slower | 0.317 (0.289–0.416) · slower |
| svelte load | 259.497 | 105.771 | 148.563 | 0.408 (0.366–0.447) · slower | 0.573 (0.527–0.631) · slower |
| svelte update | 17.730 | 15.323 | 11.094 | 0.864 (0.710–1.047) · unclear | 0.626 (0.536–0.678) · slower |
| svelte move | 9.743 | 16.597 | 17.443 | 1.703 (1.469–2.081) · faster | 1.790 (1.523–2.390) · faster |
| svelte filter | 14.893 | 12.914 | 16.787 | 0.867 (0.589–1.098) · unclear | 1.127 (0.930–1.281) · unclear |
| svelte restore | 71.312 | 36.998 | 26.554 | 0.519 (0.410–0.605) · slower | 0.372 (0.299–0.439) · slower |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 2 | 12 | 6 | 0 |
| Chrome | 1 | 18 | 1 | 0 |

## Application correctness

- Crowser passed 92/92
- Blood passed 91/92
- Chrome passed 91/92

## Executable identities

- crowser · SHA-256 `08e9cf69aad39f575ed1ae8a3590168dd8ad84489fe97a03e3081de1f0ee3655`
- blood · SHA-256 `54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef`
- chrome · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
