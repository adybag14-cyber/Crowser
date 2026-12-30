# Crowser 0.3.2 with Blood 0.1.12 and Chrome 151

These timings use isolated Linux processes and the same local fixtures. Chrome is the local headless shell. The public Chrome 159 WPT report has no timing role. Ratios above 1 favor Crowser. The verdict requires the full paired 95% bootstrap interval to lie on one side of 1.

## 48 rounds per interaction

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 19.820 | 9.311 | 16.505 | 0.470 (0.440–0.496) · slower | 0.833 (0.807–0.860) · slower |
| Parse and lay out a 1,000-row template | 14.631 | 8.093 | 16.196 | 0.553 (0.527–0.613) · slower | 1.107 (1.056–1.209) · faster |
| Update 100 of 1,000 live rows | 3.524 | 3.699 | 6.020 | 1.050 (0.945–1.140) · unclear | 1.709 (1.573–1.846) · faster |
| Select and read 500 matching rows | 1.530 | 1.529 | 2.150 | 0.999 (0.894–1.130) · unclear | 1.405 (1.288–1.509) · faster |
| Dispatch 1,000 bubbling events | 10.061 | 8.610 | 6.339 | 0.856 (0.779–0.921) · slower | 0.630 (0.573–0.673) · slower |
| Restyle and measure 1,000 rows | 4.403 | 3.865 | 11.520 | 0.878 (0.730–0.944) · slower | 2.617 (2.275–2.781) · faster |
| Parse and aggregate 10,000 objects | 10.138 | 18.421 | 5.310 | 1.817 (1.704–1.992) · faster | 0.524 (0.466–0.597) · slower |
| Build, filter and sort 10,000 records | 17.385 | 22.618 | 5.108 | 1.301 (1.231–1.436) · faster | 0.294 (0.240–0.342) · slower |
| Repaint and capture 300 tiles | 7.683 | 7.214 | 44.568 | 0.939 (0.818–1.018) · unclear | 5.801 (5.159–6.086) · faster |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 2 | 4 | 3 | 0 |
| Chrome | 5 | 4 | 0 | 0 |

## 12 rounds per framework

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| react load | 315.766 | 142.303 | 151.818 | 0.451 (0.360–0.499) · slower | 0.481 (0.414–0.521) · slower |
| react update | 146.085 | 84.152 | 23.967 | 0.576 (0.509–0.697) · slower | 0.164 (0.146–0.189) · slower |
| react move | 197.223 | 94.682 | 35.473 | 0.480 (0.403–0.548) · slower | 0.180 (0.136–0.211) · slower |
| react filter | 119.900 | 41.734 | 19.400 | 0.348 (0.292–0.428) · slower | 0.162 (0.141–0.177) · slower |
| react restore | 213.253 | 70.171 | 22.009 | 0.329 (0.301–0.381) · slower | 0.103 (0.080–0.135) · slower |
| preact load | 233.100 | 95.568 | 113.614 | 0.410 (0.311–0.498) · slower | 0.487 (0.418–0.535) · slower |
| preact update | 143.810 | 53.976 | 19.963 | 0.375 (0.318–0.443) · slower | 0.139 (0.120–0.175) · slower |
| preact move | 229.957 | 103.939 | 33.100 | 0.452 (0.378–0.539) · slower | 0.144 (0.105–0.172) · slower |
| preact filter | 136.382 | 55.854 | 20.289 | 0.410 (0.351–0.518) · slower | 0.149 (0.125–0.175) · slower |
| preact restore | 226.207 | 86.379 | 25.230 | 0.382 (0.336–0.467) · slower | 0.112 (0.092–0.121) · slower |
| vue load | 176.655 | 81.277 | 119.912 | 0.460 (0.375–0.530) · slower | 0.679 (0.605–0.741) · slower |
| vue update | 89.858 | 46.630 | 14.758 | 0.519 (0.481–0.566) · slower | 0.164 (0.154–0.176) · slower |
| vue move | 96.729 | 45.308 | 23.727 | 0.468 (0.419–0.527) · slower | 0.245 (0.213–0.300) · slower |
| vue filter | 71.062 | 30.701 | 20.547 | 0.432 (0.345–0.475) · slower | 0.289 (0.229–0.310) · slower |
| vue restore | 125.852 | 45.723 | 18.243 | 0.363 (0.321–0.450) · slower | 0.145 (0.116–0.182) · slower |
| svelte load | 283.930 | 94.897 | 138.443 | 0.334 (0.304–0.369) · slower | 0.488 (0.438–0.533) · slower |
| svelte update | 19.027 | 14.184 | 12.110 | 0.745 (0.648–0.851) · slower | 0.636 (0.543–0.743) · slower |
| svelte move | 27.149 | 10.179 | 17.115 | 0.375 (0.321–0.500) · slower | 0.630 (0.520–0.733) · slower |
| svelte filter | 24.555 | 11.028 | 15.722 | 0.449 (0.376–0.565) · slower | 0.640 (0.570–0.862) · slower |
| svelte restore | 117.899 | 31.568 | 20.207 | 0.268 (0.230–0.300) · slower | 0.171 (0.147–0.206) · slower |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 0 | 20 | 0 | 0 |
| Chrome | 0 | 20 | 0 | 0 |

[Process tree memory](PROCESS-MEMORY.md) compares the browser and its live descendants.

## Application correctness

- Crowser passed 92/92
- Blood passed 91/92
- Chrome passed 91/92

## Executable identities

- crowser · SHA-256 `56f0380ec7cdcdaf126771526f34a9178045e62fe46cd01b175f7bf6a9dd15b9`
- blood · SHA-256 `d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08`
- chrome · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
