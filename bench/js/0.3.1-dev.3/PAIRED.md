# Paired framework timings for 0.3.1-dev.2 and 0.3.1-dev.3

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.2 ms | 0.3.1-dev.3 ms | Ratio and result for 0.3.1-dev.3 |
| --- | --- | ---: | ---: | --- |
| react | load | 492.35 | 482.61 | 1.020 (0.821–1.185) · unclear |
| react | update | 296.43 | 295.40 | 1.004 (0.835–1.165) · unclear |
| react | move | 362.05 | 343.34 | 1.055 (0.978–1.116) · unclear |
| react | filter | 182.54 | 168.72 | 1.082 (0.885–1.174) · unclear |
| react | restore | 329.18 | 320.56 | 1.027 (0.921–1.220) · unclear |
| preact | load | 318.63 | 314.82 | 1.012 (0.894–1.166) · unclear |
| preact | update | 233.40 | 233.63 | 0.999 (0.923–1.137) · unclear |
| preact | move | 329.43 | 330.09 | 0.998 (0.932–1.070) · unclear |
| preact | filter | 214.61 | 234.90 | 0.914 (0.850–1.070) · unclear |
| preact | restore | 334.38 | 361.55 | 0.925 (0.879–1.032) · unclear |
| vue | load | 219.57 | 199.52 | 1.101 (0.934–1.270) · unclear |
| vue | update | 119.87 | 122.42 | 0.979 (0.847–1.129) · unclear |
| vue | move | 131.41 | 144.92 | 0.907 (0.832–1.074) · unclear |
| vue | filter | 91.84 | 93.72 | 0.980 (0.816–1.160) · unclear |
| vue | restore | 172.65 | 141.15 | 1.223 (0.990–1.368) · unclear |
| svelte | load | 300.36 | 303.60 | 0.989 (0.907–1.095) · unclear |
| svelte | update | 55.43 | 34.86 | 1.590 (1.364–1.899) · faster |
| svelte | move | 29.23 | 34.31 | 0.852 (0.758–0.954) · slower |
| svelte | filter | 29.83 | 30.64 | 0.973 (0.860–1.170) · unclear |
| svelte | restore | 136.78 | 135.65 | 1.008 (0.943–1.077) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
