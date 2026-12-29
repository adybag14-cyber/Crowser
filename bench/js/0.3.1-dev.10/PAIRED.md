# Paired framework timings for 0.3.1-dev.9 and 0.3.1-dev.10

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.9 ms | 0.3.1-dev.10 ms | Ratio and result for 0.3.1-dev.10 |
| --- | --- | ---: | ---: | --- |
| react | load | 414.20 | 451.89 | 0.917 (0.841–1.111) · unclear |
| react | update | 246.23 | 273.51 | 0.900 (0.798–1.143) · unclear |
| react | move | 334.61 | 309.61 | 1.081 (0.945–1.207) · unclear |
| react | filter | 163.83 | 139.33 | 1.176 (1.025–1.240) · faster |
| react | restore | 333.03 | 297.39 | 1.120 (0.951–1.309) · unclear |
| preact | load | 360.68 | 324.18 | 1.113 (0.954–1.334) · unclear |
| preact | update | 226.19 | 223.13 | 1.014 (0.907–1.193) · unclear |
| preact | move | 349.05 | 337.98 | 1.033 (0.907–1.313) · unclear |
| preact | filter | 217.20 | 208.53 | 1.042 (0.821–1.208) · unclear |
| preact | restore | 356.32 | 323.44 | 1.102 (0.916–1.254) · unclear |
| vue | load | 209.12 | 215.14 | 0.972 (0.854–1.102) · unclear |
| vue | update | 111.26 | 93.54 | 1.189 (1.080–1.244) · faster |
| vue | move | 120.07 | 111.68 | 1.075 (1.028–1.204) · faster |
| vue | filter | 80.30 | 83.68 | 0.960 (0.796–1.071) · unclear |
| vue | restore | 127.34 | 138.54 | 0.919 (0.811–1.030) · unclear |
| svelte | load | 283.44 | 285.37 | 0.993 (0.907–1.130) · unclear |
| svelte | update | 35.37 | 33.30 | 1.062 (0.878–1.275) · unclear |
| svelte | move | 30.87 | 31.27 | 0.987 (0.873–1.235) · unclear |
| svelte | filter | 29.61 | 26.16 | 1.132 (0.873–1.304) · unclear |
| svelte | restore | 137.42 | 136.45 | 1.007 (0.904–1.298) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
