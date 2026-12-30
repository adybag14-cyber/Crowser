# Paired framework timings for 0.3.2-dev.28 and 0.3.2-dev.39

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.28 ms | 0.3.2-dev.39 ms | Ratio and result for 0.3.2-dev.39 |
| --- | --- | ---: | ---: | --- |
| react | load | 396.22 | 357.58 | 1.108 (0.978–1.377) · unclear |
| react | update | 255.96 | 215.71 | 1.187 (1.001–1.397) · faster |
| react | move | 299.92 | 293.77 | 1.021 (0.895–1.400) · unclear |
| react | filter | 159.55 | 123.02 | 1.297 (1.146–1.605) · faster |
| react | restore | 288.04 | 244.65 | 1.177 (1.016–1.406) · faster |
| preact | load | 278.66 | 242.47 | 1.149 (1.008–1.354) · faster |
| preact | update | 194.56 | 168.92 | 1.152 (1.069–1.496) · faster |
| preact | move | 278.16 | 232.83 | 1.195 (1.113–1.344) · faster |
| preact | filter | 178.71 | 174.15 | 1.026 (0.910–1.263) · unclear |
| preact | restore | 280.14 | 246.06 | 1.138 (1.047–1.306) · faster |
| vue | load | 185.56 | 170.64 | 1.087 (0.974–1.185) · unclear |
| vue | update | 108.64 | 90.21 | 1.204 (1.001–1.293) · faster |
| vue | move | 109.92 | 109.09 | 1.008 (0.900–1.189) · unclear |
| vue | filter | 83.28 | 74.44 | 1.119 (0.975–1.254) · unclear |
| vue | restore | 120.35 | 121.20 | 0.993 (0.842–1.054) · unclear |
| svelte | load | 273.72 | 240.14 | 1.140 (1.049–1.193) · faster |
| svelte | update | 29.22 | 27.63 | 1.057 (0.965–1.317) · unclear |
| svelte | move | 28.31 | 23.88 | 1.185 (1.004–1.281) · faster |
| svelte | filter | 25.25 | 23.71 | 1.065 (0.841–1.284) · unclear |
| svelte | restore | 124.68 | 96.99 | 1.285 (1.193–1.450) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
