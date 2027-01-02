# Crowser 0.3.4 with Blood 0.1.14 and Chrome 151 · Linux musl x64 download

This trial used the executable from the [portable archive](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/crowser-0.3.4-linux-musl-x64.tar.gz). The executable digest matches the [build record](../../../dev/0.3.4-downloads.json). The [native CPU build](../current/README.md) ran separately on the same machine.

These timings use isolated Linux processes and the same local fixtures. Chrome is the local headless shell. The public Chrome 159 WPT report has no timing role. Ratios above 1 favor Crowser. The verdict requires the full paired 95% bootstrap interval to lie on one side of 1.

## 48 rounds per interaction

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 9.620 | 9.147 | 16.576 | 0.951 (0.892–1.055) · unclear | 1.723 (1.565–1.859) · faster |
| Parse and lay out a 1,000-row template | 4.682 | 7.358 | 14.818 | 1.572 (1.302–1.770) · faster | 3.165 (2.909–3.595) · faster |
| Update 100 of 1,000 live rows | 1.751 | 3.678 | 5.102 | 2.101 (1.790–2.339) · faster | 2.914 (2.576–3.187) · faster |
| Select and read 500 matching rows | 1.618 | 1.394 | 2.688 | 0.861 (0.756–1.042) · unclear | 1.661 (1.441–1.952) · faster |
| Dispatch 1,000 bubbling events | 7.472 | 8.105 | 6.189 | 1.085 (0.940–1.227) · unclear | 0.828 (0.707–0.967) · slower |
| Restyle and measure 1,000 rows | 3.120 | 3.319 | 10.798 | 1.064 (0.920–1.212) · unclear | 3.461 (2.972–3.951) · faster |
| Parse and aggregate 10,000 objects | 5.732 | 17.375 | 5.818 | 3.031 (2.849–3.426) · faster | 1.015 (0.950–1.153) · unclear |
| Build, filter and sort 10,000 records | 5.095 | 10.038 | 6.446 | 1.970 (1.697–2.305) · faster | 1.265 (1.061–1.409) · faster |
| Repaint and capture 300 tiles | 8.675 | 8.541 | 45.138 | 0.985 (0.889–1.152) · unclear | 5.203 (4.683–6.104) · faster |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 4 | 0 | 5 | 0 |
| Chrome | 7 | 1 | 1 | 0 |

## Measured time by framework

We added the durations within each round and took the median of those totals. The first table covers load, update, move, filter and restore. The second omits the initial load. Both exclude validation, setup and resets. Each interval resamples paired rounds. These summaries use the same 20 operations as the detailed results below.

### All five operations

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 550.017 | 410.841 | 257.645 | 0.747 (0.663–0.830) · slower | 0.468 (0.439–0.510) · slower |
| Preact | 468.997 | 461.507 | 198.611 | 0.984 (0.844–1.049) · unclear | 0.423 (0.393–0.454) · slower |
| Vue | 342.738 | 239.564 | 192.074 | 0.699 (0.644–0.788) · slower | 0.560 (0.522–0.626) · slower |
| Svelte | 317.293 | 171.996 | 214.030 | 0.542 (0.480–0.615) · slower | 0.675 (0.602–0.719) · slower |

### After load

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| React | 325.732 | 287.087 | 102.588 | 0.881 (0.767–0.985) · slower | 0.315 (0.297–0.359) · slower |
| Preact | 341.139 | 372.332 | 92.294 | 1.091 (0.890–1.150) · unclear | 0.271 (0.249–0.294) · slower |
| Vue | 213.992 | 171.768 | 77.517 | 0.803 (0.697–0.876) · slower | 0.362 (0.331–0.391) · slower |
| Svelte | 98.119 | 73.984 | 72.167 | 0.754 (0.652–0.826) · slower | 0.736 (0.653–0.788) · slower |

## 12 rounds per framework

| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| react load | 227.042 | 124.670 | 151.196 | 0.549 (0.450–0.633) · slower | 0.666 (0.590–0.730) · slower |
| react update | 78.026 | 72.304 | 25.350 | 0.927 (0.807–1.068) · unclear | 0.325 (0.286–0.353) · slower |
| react move | 77.292 | 85.333 | 33.409 | 1.104 (0.891–1.321) · unclear | 0.432 (0.349–0.573) · slower |
| react filter | 56.998 | 42.914 | 20.456 | 0.753 (0.668–0.833) · slower | 0.359 (0.325–0.408) · slower |
| react restore | 106.193 | 78.915 | 25.471 | 0.743 (0.585–0.897) · slower | 0.240 (0.201–0.287) · slower |
| preact load | 123.021 | 94.425 | 111.651 | 0.768 (0.623–0.827) · slower | 0.908 (0.740–0.952) · slower |
| preact update | 59.260 | 59.493 | 19.472 | 1.004 (0.810–1.132) · unclear | 0.329 (0.305–0.357) · slower |
| preact move | 91.190 | 136.090 | 31.000 | 1.492 (0.964–1.706) · unclear | 0.340 (0.257–0.409) · slower |
| preact filter | 93.220 | 63.645 | 18.651 | 0.683 (0.627–0.787) · slower | 0.200 (0.179–0.228) · slower |
| preact restore | 97.230 | 107.395 | 21.803 | 1.105 (1.016–1.226) · faster | 0.224 (0.203–0.253) · slower |
| vue load | 128.051 | 76.849 | 116.693 | 0.600 (0.574–0.689) · slower | 0.911 (0.861–1.102) · unclear |
| vue update | 45.175 | 46.655 | 13.744 | 1.033 (0.939–1.245) · unclear | 0.304 (0.275–0.359) · slower |
| vue move | 72.146 | 45.627 | 22.523 | 0.632 (0.560–0.706) · slower | 0.312 (0.278–0.360) · slower |
| vue filter | 36.819 | 30.393 | 19.391 | 0.825 (0.680–0.943) · slower | 0.527 (0.476–0.617) · slower |
| vue restore | 56.774 | 46.583 | 19.122 | 0.820 (0.749–0.902) · slower | 0.337 (0.309–0.364) · slower |
| svelte load | 210.860 | 97.067 | 139.517 | 0.460 (0.395–0.520) · slower | 0.662 (0.573–0.706) · slower |
| svelte update | 15.440 | 16.178 | 10.609 | 1.048 (0.839–1.203) · unclear | 0.687 (0.614–0.852) · slower |
| svelte move | 7.846 | 15.121 | 18.256 | 1.927 (1.442–2.783) · faster | 2.327 (1.841–3.316) · faster |
| svelte filter | 16.813 | 10.918 | 16.830 | 0.649 (0.530–0.784) · slower | 1.001 (0.970–1.158) · unclear |
| svelte restore | 59.003 | 32.722 | 26.158 | 0.555 (0.467–0.624) · slower | 0.443 (0.367–0.489) · slower |

| Control | Crowser faster | Slower | Inconclusive | Unranked |
| --- | ---: | ---: | ---: | ---: |
| Blood | 2 | 12 | 6 | 0 |
| Chrome | 1 | 17 | 2 | 0 |

## Executable identities

- crowser · SHA-256 `38950e84178f3cf9e45b7b4d35df14bddfa43f50a53f10e8a431029f269b47e4`
- blood · SHA-256 `54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef`
- chrome · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`
