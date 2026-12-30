# Paired framework timings for 0.3.2-dev.5 and 0.3.2-dev.18

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.5 ms | 0.3.2-dev.18 ms | Ratio and result for 0.3.2-dev.18 |
| --- | --- | ---: | ---: | --- |
| react | load | 378.33 | 414.09 | 0.914 (0.836–1.044) · unclear |
| react | update | 216.54 | 248.03 | 0.873 (0.779–1.054) · unclear |
| react | move | 282.05 | 306.56 | 0.920 (0.846–1.028) · unclear |
| react | filter | 153.50 | 148.72 | 1.032 (0.865–1.094) · unclear |
| react | restore | 267.64 | 282.15 | 0.949 (0.805–1.131) · unclear |
| preact | load | 264.24 | 272.66 | 0.969 (0.843–1.045) · unclear |
| preact | update | 199.28 | 201.24 | 0.990 (0.867–1.175) · unclear |
| preact | move | 269.62 | 290.76 | 0.927 (0.876–1.058) · unclear |
| preact | filter | 181.44 | 190.80 | 0.951 (0.822–1.076) · unclear |
| preact | restore | 311.87 | 301.62 | 1.034 (0.898–1.120) · unclear |
| vue | load | 191.19 | 183.05 | 1.044 (0.852–1.215) · unclear |
| vue | update | 107.45 | 105.32 | 1.020 (0.870–1.063) · unclear |
| vue | move | 117.42 | 105.97 | 1.108 (1.030–1.407) · faster |
| vue | filter | 79.94 | 81.41 | 0.982 (0.872–1.323) · unclear |
| vue | restore | 130.23 | 129.14 | 1.008 (0.912–1.218) · unclear |
| svelte | load | 268.53 | 283.83 | 0.946 (0.812–1.122) · unclear |
| svelte | update | 28.21 | 28.27 | 0.998 (0.723–1.166) · unclear |
| svelte | move | 27.93 | 26.66 | 1.048 (0.817–1.307) · unclear |
| svelte | filter | 22.29 | 24.54 | 0.908 (0.741–1.052) · unclear |
| svelte | restore | 120.54 | 124.88 | 0.965 (0.866–1.081) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
