# Paired framework timings for 0.3.1-dev.7 and 0.3.1-dev.8

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.7 ms | 0.3.1-dev.8 ms | Ratio and result for 0.3.1-dev.8 |
| --- | --- | ---: | ---: | --- |
| react | load | 407.44 | 391.73 | 1.040 (0.957–1.211) · unclear |
| react | update | 242.50 | 261.69 | 0.927 (0.849–1.169) · unclear |
| react | move | 330.03 | 356.20 | 0.927 (0.749–1.070) · unclear |
| react | filter | 134.64 | 147.28 | 0.914 (0.767–1.081) · unclear |
| react | restore | 298.85 | 300.10 | 0.996 (0.896–1.034) · unclear |
| preact | load | 301.02 | 335.81 | 0.896 (0.750–1.122) · unclear |
| preact | update | 218.20 | 211.37 | 1.032 (0.851–1.247) · unclear |
| preact | move | 341.32 | 312.76 | 1.091 (0.842–1.192) · unclear |
| preact | filter | 219.11 | 199.16 | 1.100 (0.918–1.270) · unclear |
| preact | restore | 345.89 | 348.99 | 0.991 (0.855–1.084) · unclear |
| vue | load | 215.78 | 222.23 | 0.971 (0.803–1.087) · unclear |
| vue | update | 122.25 | 140.51 | 0.870 (0.741–0.977) · slower |
| vue | move | 123.57 | 148.15 | 0.834 (0.805–1.017) · unclear |
| vue | filter | 102.23 | 94.61 | 1.080 (0.736–1.393) · unclear |
| vue | restore | 157.49 | 147.53 | 1.067 (0.867–1.205) · unclear |
| svelte | load | 291.10 | 280.59 | 1.037 (0.981–1.102) · unclear |
| svelte | update | 32.42 | 35.19 | 0.921 (0.796–1.056) · unclear |
| svelte | move | 32.25 | 28.72 | 1.123 (0.974–1.308) · unclear |
| svelte | filter | 30.51 | 28.54 | 1.069 (0.892–1.219) · unclear |
| svelte | restore | 130.42 | 145.62 | 0.896 (0.833–1.293) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
