# Paired framework timings for 0.3.2-dev.49 and 0.3.2-dev.60

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.49 ms | 0.3.2-dev.60 ms | Ratio and result for 0.3.2-dev.60 |
| --- | --- | ---: | ---: | --- |
| react | load | 332.41 | 327.64 | 1.015 (0.883–1.079) · unclear |
| react | update | 185.36 | 155.21 | 1.194 (1.007–1.366) · faster |
| react | move | 229.56 | 236.56 | 0.970 (0.897–1.158) · unclear |
| react | filter | 119.96 | 111.77 | 1.073 (0.879–1.175) · unclear |
| react | restore | 259.46 | 228.39 | 1.136 (0.968–1.293) · unclear |
| preact | load | 228.35 | 224.03 | 1.019 (0.936–1.254) · unclear |
| preact | update | 165.13 | 149.49 | 1.105 (0.900–1.250) · unclear |
| preact | move | 216.26 | 220.00 | 0.983 (0.958–1.222) · unclear |
| preact | filter | 153.82 | 134.90 | 1.140 (0.992–1.248) · unclear |
| preact | restore | 263.30 | 252.50 | 1.043 (0.978–1.156) · unclear |
| vue | load | 178.18 | 176.62 | 1.009 (0.933–1.150) · unclear |
| vue | update | 82.14 | 82.53 | 0.995 (0.850–1.154) · unclear |
| vue | move | 101.37 | 111.92 | 0.906 (0.805–1.090) · unclear |
| vue | filter | 66.26 | 66.76 | 0.992 (0.872–1.224) · unclear |
| vue | restore | 122.03 | 118.88 | 1.027 (0.927–1.309) · unclear |
| svelte | load | 252.36 | 259.60 | 0.972 (0.857–1.056) · unclear |
| svelte | update | 20.03 | 18.73 | 1.069 (0.838–1.158) · unclear |
| svelte | move | 27.14 | 25.94 | 1.046 (0.760–1.291) · unclear |
| svelte | filter | 19.88 | 20.81 | 0.955 (0.852–1.152) · unclear |
| svelte | restore | 94.99 | 92.21 | 1.030 (0.883–1.145) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
