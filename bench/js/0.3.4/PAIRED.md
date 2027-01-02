# Paired framework timings for 0.3.3 and 0.3.4

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.3 ms | 0.3.4 ms | Ratio and result for 0.3.4 |
| --- | --- | ---: | ---: | --- |
| react | load | 347.11 | 308.74 | 1.124 (1.031–1.253) · faster |
| react | update | 105.54 | 91.74 | 1.150 (1.040–1.295) · faster |
| react | move | 174.85 | 106.42 | 1.643 (1.470–2.044) · faster |
| react | filter | 69.70 | 57.09 | 1.221 (1.055–1.454) · faster |
| react | restore | 147.73 | 120.57 | 1.225 (1.053–1.357) · faster |
| preact | load | 189.02 | 136.39 | 1.386 (1.185–1.554) · faster |
| preact | update | 85.07 | 58.25 | 1.460 (1.191–1.577) · faster |
| preact | move | 97.28 | 84.36 | 1.153 (0.973–1.285) · unclear |
| preact | filter | 74.08 | 88.68 | 0.835 (0.732–0.924) · slower |
| preact | restore | 190.09 | 102.07 | 1.862 (1.641–2.066) · faster |
| vue | load | 147.88 | 106.54 | 1.388 (1.244–1.481) · faster |
| vue | update | 47.50 | 38.20 | 1.243 (1.161–1.346) · faster |
| vue | move | 42.85 | 65.03 | 0.659 (0.558–0.791) · slower |
| vue | filter | 34.76 | 33.21 | 1.046 (0.877–1.275) · unclear |
| vue | restore | 60.14 | 49.17 | 1.223 (1.079–1.322) · faster |
| svelte | load | 251.96 | 219.12 | 1.150 (1.039–1.289) · faster |
| svelte | update | 16.22 | 15.89 | 1.021 (0.888–1.120) · unclear |
| svelte | move | 8.25 | 8.62 | 0.958 (0.756–1.130) · unclear |
| svelte | filter | 13.49 | 15.91 | 0.848 (0.753–0.938) · slower |
| svelte | restore | 65.85 | 65.33 | 1.008 (0.879–1.107) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](current/README.md)
