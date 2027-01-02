# Crowser 0.3.4 with Blood 0.1.14 and Chrome 151

These timings use isolated Linux processes and the same local fixtures. Chrome is the local headless shell. The public Chrome 159 WPT report has no timing role. Ratios above 1 favor Crowser. The verdict requires the full paired 95% bootstrap interval to lie on one side of 1.

## 48 rounds per interaction

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 7.421 | 8.475 | 15.276 | 1.142 (0.954–1.245) · unclear | 2.058 (1.796–2.210) · faster |
| Parse and lay out a 1,000-row template | 4.922 | 7.927 | 16.958 | 1.611 (1.420–1.857) · faster | 3.446 (3.148–3.831) · faster |
| Update 100 of 1,000 live rows | 1.962 | 3.787 | 5.601 | 1.930 (1.786–2.110) · faster | 2.855 (2.525–3.192) · faster |
| Select and read 500 matching rows | 1.824 | 1.644 | 2.669 | 0.901 (0.753–1.047) · unclear | 1.463 (1.247–1.690) · faster |
| Dispatch 1,000 bubbling events | 9.048 | 9.505 | 7.412 | 1.051 (0.954–1.178) · unclear | 0.819 (0.726–0.937) · slower |
| Restyle and measure 1,000 rows | 3.445 | 4.217 | 12.301 | 1.224 (1.105–1.361) · faster | 3.570 (3.292–3.923) · faster |
| Parse and aggregate 10,000 objects | 5.037 | 15.574 | 5.739 | 3.092 (2.647–3.494) · faster | 1.139 (0.930–1.344) · unclear |
| Build, filter and sort 10,000 records | 5.364 | 11.924 | 6.191 | 2.223 (1.934–2.404) · faster | 1.154 (0.956–1.352) · unclear |
| Repaint and capture 300 tiles | 7.776 | 8.261 | 44.679 | 1.062 (0.953–1.258) · unclear | 5.746 (5.105–6.732) · faster |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 5 | 0 | 4 | 0 |
| Chrome | 6 | 1 | 2 | 0 |

## Measured time by framework

We added the durations within each round and took the median of those totals. The first table covers load, update, move, filter and restore. The second omits the initial load. Both exclude validation, setup and resets. Each interval resamples paired rounds. These summaries use the same 20 operations as the detailed results below.

### All five operations

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 536.795 | 359.993 | 253.513 | 0.671 (0.619–0.750) · slower | 0.472 (0.436–0.543) · slower |
| Preact | 483.483 | 430.672 | 210.527 | 0.891 (0.808–0.980) · slower | 0.435 (0.386–0.455) · slower |
| Vue | 305.300 | 235.216 | 193.397 | 0.770 (0.709–0.852) · slower | 0.633 (0.590–0.653) · slower |
| Svelte | 302.396 | 170.110 | 207.895 | 0.563 (0.516–0.613) · slower | 0.687 (0.623–0.743) · slower |

### After load

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 298.304 | 255.476 | 99.790 | 0.856 (0.783–0.927) · slower | 0.335 (0.308–0.399) · slower |
| Preact | 351.223 | 332.505 | 95.736 | 0.947 (0.874–1.065) · unclear | 0.273 (0.242–0.292) · slower |
| Vue | 185.694 | 160.256 | 80.699 | 0.863 (0.777–0.958) · slower | 0.435 (0.390–0.476) · slower |
| Svelte | 90.283 | 73.062 | 67.145 | 0.809 (0.656–0.892) · slower | 0.744 (0.614–0.844) · slower |

## 12 rounds per framework

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| react load | 236.167 | 106.066 | 154.200 | 0.449 (0.419–0.519) · slower | 0.653 (0.576–0.760) · slower |
| react update | 73.262 | 64.952 | 26.070 | 0.887 (0.777–0.987) · slower | 0.356 (0.323–0.376) · slower |
| react move | 75.221 | 77.182 | 31.987 | 1.026 (0.899–1.335) · unclear | 0.425 (0.377–0.555) · slower |
| react filter | 50.866 | 39.836 | 19.590 | 0.783 (0.682–0.864) · slower | 0.385 (0.316–0.461) · slower |
| react restore | 93.620 | 68.359 | 24.149 | 0.730 (0.636–0.824) · slower | 0.258 (0.226–0.283) · slower |
| preact load | 137.289 | 100.319 | 112.851 | 0.731 (0.602–0.803) · slower | 0.822 (0.719–0.909) · slower |
| preact update | 65.216 | 56.174 | 20.314 | 0.861 (0.734–0.941) · slower | 0.311 (0.264–0.342) · slower |
| preact move | 91.074 | 121.475 | 35.514 | 1.334 (1.252–1.639) · faster | 0.390 (0.278–0.421) · slower |
| preact filter | 95.783 | 58.538 | 21.423 | 0.611 (0.546–0.725) · slower | 0.224 (0.194–0.261) · slower |
| preact restore | 104.760 | 98.675 | 23.162 | 0.942 (0.804–1.206) · unclear | 0.221 (0.176–0.277) · slower |
| vue load | 118.899 | 74.944 | 111.500 | 0.630 (0.564–0.758) · slower | 0.938 (0.871–1.036) · unclear |
| vue update | 41.086 | 44.948 | 15.299 | 1.094 (0.936–1.309) · unclear | 0.372 (0.315–0.423) · slower |
| vue move | 67.726 | 43.305 | 26.693 | 0.639 (0.579–0.679) · slower | 0.394 (0.312–0.466) · slower |
| vue filter | 30.492 | 30.147 | 20.395 | 0.989 (0.923–1.071) · unclear | 0.669 (0.578–0.750) · slower |
| vue restore | 49.881 | 44.949 | 18.422 | 0.901 (0.775–0.999) · slower | 0.369 (0.335–0.439) · slower |
| svelte load | 206.491 | 98.749 | 136.912 | 0.478 (0.406–0.501) · slower | 0.663 (0.554–0.729) · slower |
| svelte update | 14.502 | 14.683 | 10.721 | 1.013 (0.844–1.242) · unclear | 0.739 (0.650–0.906) · slower |
| svelte move | 5.569 | 13.908 | 17.586 | 2.497 (1.817–2.789) · faster | 3.158 (2.378–3.599) · faster |
| svelte filter | 16.055 | 11.570 | 17.703 | 0.721 (0.600–0.925) · slower | 1.103 (0.957–1.395) · unclear |
| svelte restore | 60.057 | 32.015 | 22.706 | 0.533 (0.473–0.673) · slower | 0.378 (0.330–0.445) · slower |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 2 | 13 | 5 | 0 |
| Chrome | 1 | 17 | 2 | 0 |

[Process tree memory](PROCESS-MEMORY.md) compares the browser and its live descendants.

## Application correctness

- Crowser passed 92/92
- Blood passed 91/92
- Chrome passed 91/92

## Executable identities

- crowser · SHA-256 `4c3df9992542da6aa2a835679311f0e74e42fab91f3ce2dddcd2dc7f614a744a`
- blood · SHA-256 `54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef`
- chrome · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
