# Paired framework timings for 0.3.1-dev.12 and 0.3.1-dev.13

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.12 ms | 0.3.1-dev.13 ms | Ratio and result for 0.3.1-dev.13 |
| --- | --- | ---: | ---: | --- |
| react | load | 422.83 | 399.32 | 1.059 (0.829–1.182) · unclear |
| react | update | 230.83 | 238.06 | 0.970 (0.895–1.118) · unclear |
| react | move | 305.44 | 299.37 | 1.020 (0.858–1.172) · unclear |
| react | filter | 152.28 | 158.24 | 0.962 (0.858–1.127) · unclear |
| react | restore | 289.53 | 288.92 | 1.002 (0.876–1.118) · unclear |
| preact | load | 306.29 | 335.54 | 0.913 (0.798–1.067) · unclear |
| preact | update | 202.64 | 204.18 | 0.992 (0.849–1.083) · unclear |
| preact | move | 320.17 | 314.92 | 1.017 (0.866–1.159) · unclear |
| preact | filter | 209.21 | 220.71 | 0.948 (0.844–1.148) · unclear |
| preact | restore | 336.97 | 360.07 | 0.936 (0.834–1.051) · unclear |
| vue | load | 245.41 | 233.51 | 1.051 (0.930–1.182) · unclear |
| vue | update | 125.48 | 123.87 | 1.013 (0.984–1.093) · unclear |
| vue | move | 139.89 | 138.30 | 1.012 (0.845–1.124) · unclear |
| vue | filter | 108.57 | 109.35 | 0.993 (0.891–1.122) · unclear |
| vue | restore | 158.55 | 170.59 | 0.929 (0.868–1.112) · unclear |
| svelte | load | 288.27 | 299.44 | 0.963 (0.776–1.044) · unclear |
| svelte | update | 31.48 | 33.34 | 0.944 (0.774–1.061) · unclear |
| svelte | move | 27.51 | 31.08 | 0.885 (0.793–1.024) · unclear |
| svelte | filter | 25.33 | 29.88 | 0.848 (0.736–0.972) · slower |
| svelte | restore | 115.18 | 136.70 | 0.843 (0.720–1.028) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
