# Paired framework timings for 0.3.1-dev.14 and 0.3.1-dev.16

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.14 ms | 0.3.1-dev.16 ms | Ratio and result for 0.3.1-dev.16 |
| --- | --- | ---: | ---: | --- |
| react | load | 496.43 | 447.51 | 1.109 (0.923–1.269) · unclear |
| react | update | 253.55 | 262.64 | 0.965 (0.821–1.106) · unclear |
| react | move | 300.59 | 326.68 | 0.920 (0.831–1.149) · unclear |
| react | filter | 180.16 | 166.55 | 1.082 (0.953–1.128) · unclear |
| react | restore | 314.99 | 303.53 | 1.038 (0.995–1.125) · unclear |
| preact | load | 363.80 | 309.78 | 1.174 (0.898–1.247) · unclear |
| preact | update | 212.52 | 233.86 | 0.909 (0.802–1.091) · unclear |
| preact | move | 323.03 | 302.47 | 1.068 (0.798–1.256) · unclear |
| preact | filter | 188.58 | 227.54 | 0.829 (0.739–1.018) · unclear |
| preact | restore | 317.89 | 319.12 | 0.996 (0.804–1.101) · unclear |
| vue | load | 205.63 | 202.12 | 1.017 (0.916–1.167) · unclear |
| vue | update | 107.51 | 111.03 | 0.968 (0.795–1.187) · unclear |
| vue | move | 114.33 | 127.59 | 0.896 (0.823–1.115) · unclear |
| vue | filter | 96.72 | 91.32 | 1.059 (0.919–1.243) · unclear |
| vue | restore | 140.33 | 140.78 | 0.997 (0.892–1.081) · unclear |
| svelte | load | 290.36 | 302.97 | 0.958 (0.867–1.103) · unclear |
| svelte | update | 32.21 | 31.65 | 1.017 (0.894–1.197) · unclear |
| svelte | move | 33.26 | 26.25 | 1.267 (0.927–1.614) · unclear |
| svelte | filter | 27.33 | 27.38 | 0.998 (0.841–1.169) · unclear |
| svelte | restore | 138.36 | 127.07 | 1.089 (0.978–1.157) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
