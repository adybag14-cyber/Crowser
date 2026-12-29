# Paired framework timings for 0.3.1-dev.5 and 0.3.1-dev.6

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.5 ms | 0.3.1-dev.6 ms | Ratio and result for 0.3.1-dev.6 |
| --- | --- | ---: | ---: | --- |
| react | load | 527.66 | 436.28 | 1.209 (1.052–1.297) · faster |
| react | update | 305.22 | 292.44 | 1.044 (0.909–1.345) · unclear |
| react | move | 377.73 | 361.39 | 1.045 (0.906–1.252) · unclear |
| react | filter | 196.87 | 149.98 | 1.313 (1.043–1.453) · faster |
| react | restore | 373.67 | 319.34 | 1.170 (0.960–1.322) · unclear |
| preact | load | 373.25 | 361.37 | 1.033 (0.918–1.133) · unclear |
| preact | update | 265.22 | 255.66 | 1.037 (0.957–1.194) · unclear |
| preact | move | 397.39 | 346.86 | 1.146 (0.905–1.356) · unclear |
| preact | filter | 274.30 | 239.02 | 1.148 (0.928–1.346) · unclear |
| preact | restore | 404.55 | 378.60 | 1.069 (0.915–1.390) · unclear |
| vue | load | 243.37 | 251.66 | 0.967 (0.906–1.086) · unclear |
| vue | update | 141.47 | 134.18 | 1.054 (0.908–1.152) · unclear |
| vue | move | 149.17 | 150.18 | 0.993 (0.873–1.106) · unclear |
| vue | filter | 105.07 | 103.29 | 1.017 (0.870–1.272) · unclear |
| vue | restore | 175.73 | 172.93 | 1.016 (0.845–1.212) · unclear |
| svelte | load | 322.08 | 326.39 | 0.987 (0.755–1.148) · unclear |
| svelte | update | 39.12 | 40.85 | 0.958 (0.804–1.216) · unclear |
| svelte | move | 38.31 | 36.56 | 1.048 (0.876–1.228) · unclear |
| svelte | filter | 33.61 | 32.59 | 1.031 (0.879–1.146) · unclear |
| svelte | restore | 166.91 | 151.43 | 1.102 (0.926–1.282) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
