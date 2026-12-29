# Paired framework timings for 0.3.1 and 0.3.2-dev.4

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1 ms | 0.3.2-dev.4 ms | Ratio and result for 0.3.2-dev.4 |
| --- | --- | ---: | ---: | --- |
| react | load | 391.64 | 352.22 | 1.112 (0.906–1.293) · unclear |
| react | update | 223.53 | 211.92 | 1.055 (0.918–1.226) · unclear |
| react | move | 303.07 | 286.44 | 1.058 (0.856–1.191) · unclear |
| react | filter | 152.18 | 142.06 | 1.071 (0.926–1.253) · unclear |
| react | restore | 275.19 | 235.62 | 1.168 (1.076–1.211) · faster |
| preact | load | 330.52 | 305.35 | 1.082 (0.860–1.328) · unclear |
| preact | update | 217.39 | 203.58 | 1.068 (0.896–1.404) · unclear |
| preact | move | 340.89 | 307.00 | 1.110 (0.924–1.306) · unclear |
| preact | filter | 196.94 | 212.75 | 0.926 (0.809–1.108) · unclear |
| preact | restore | 347.00 | 318.93 | 1.088 (0.908–1.234) · unclear |
| vue | load | 217.12 | 212.73 | 1.021 (0.853–1.172) · unclear |
| vue | update | 127.96 | 118.56 | 1.079 (0.891–1.194) · unclear |
| vue | move | 140.95 | 141.72 | 0.995 (0.893–1.296) · unclear |
| vue | filter | 112.49 | 96.52 | 1.165 (0.911–1.420) · unclear |
| vue | restore | 170.15 | 148.78 | 1.144 (1.011–1.252) · faster |
| svelte | load | 272.94 | 271.07 | 1.007 (0.888–1.088) · unclear |
| svelte | update | 29.70 | 29.12 | 1.020 (0.809–1.286) · unclear |
| svelte | move | 27.48 | 26.49 | 1.038 (0.951–1.280) · unclear |
| svelte | filter | 25.56 | 26.75 | 0.956 (0.774–1.351) · unclear |
| svelte | restore | 124.64 | 121.92 | 1.022 (0.843–1.150) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
