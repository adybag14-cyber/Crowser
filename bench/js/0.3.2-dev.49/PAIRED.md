# Paired framework timings for 0.3.2-dev.43 and 0.3.2-dev.49

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.43 ms | 0.3.2-dev.49 ms | Ratio and result for 0.3.2-dev.49 |
| --- | --- | ---: | ---: | --- |
| react | load | 339.24 | 314.57 | 1.078 (0.966–1.188) · unclear |
| react | update | 201.12 | 165.19 | 1.218 (1.061–1.308) · faster |
| react | move | 213.90 | 221.59 | 0.965 (0.898–1.132) · unclear |
| react | filter | 102.99 | 97.96 | 1.051 (0.850–1.220) · unclear |
| react | restore | 221.71 | 213.99 | 1.036 (0.903–1.070) · unclear |
| preact | load | 229.15 | 227.85 | 1.006 (0.878–1.214) · unclear |
| preact | update | 141.16 | 140.74 | 1.003 (0.880–1.156) · unclear |
| preact | move | 233.77 | 213.75 | 1.094 (0.909–1.219) · unclear |
| preact | filter | 158.93 | 142.77 | 1.113 (1.009–1.235) · faster |
| preact | restore | 263.29 | 240.09 | 1.097 (0.997–1.232) · unclear |
| vue | load | 170.69 | 154.71 | 1.103 (0.995–1.224) · unclear |
| vue | update | 86.19 | 76.20 | 1.131 (0.993–1.235) · unclear |
| vue | move | 108.85 | 114.88 | 0.948 (0.811–1.101) · unclear |
| vue | filter | 71.80 | 67.08 | 1.070 (0.935–1.164) · unclear |
| vue | restore | 128.94 | 117.43 | 1.098 (0.958–1.238) · unclear |
| svelte | load | 279.88 | 279.89 | 1.000 (0.874–1.141) · unclear |
| svelte | update | 19.75 | 21.05 | 0.938 (0.811–1.113) · unclear |
| svelte | move | 24.11 | 24.56 | 0.982 (0.742–1.255) · unclear |
| svelte | filter | 22.21 | 23.69 | 0.938 (0.821–1.131) · unclear |
| svelte | restore | 104.17 | 105.35 | 0.989 (0.885–1.112) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
