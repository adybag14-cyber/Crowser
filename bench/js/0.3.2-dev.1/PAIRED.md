# Paired framework timings for 0.3.1 and 0.3.2-dev.1

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1 ms | 0.3.2-dev.1 ms | Ratio and result for 0.3.2-dev.1 |
| --- | --- | ---: | ---: | --- |
| react | load | 382.38 | 389.50 | 0.982 (0.815–1.126) · unclear |
| react | update | 236.87 | 219.38 | 1.080 (0.877–1.192) · unclear |
| react | move | 292.46 | 332.19 | 0.880 (0.783–1.198) · unclear |
| react | filter | 160.22 | 166.40 | 0.963 (0.846–1.157) · unclear |
| react | restore | 268.64 | 254.77 | 1.054 (0.875–1.209) · unclear |
| preact | load | 300.84 | 336.41 | 0.894 (0.790–1.118) · unclear |
| preact | update | 196.96 | 221.49 | 0.889 (0.800–1.062) · unclear |
| preact | move | 297.51 | 314.92 | 0.945 (0.827–1.075) · unclear |
| preact | filter | 194.83 | 195.32 | 0.998 (0.920–1.094) · unclear |
| preact | restore | 353.17 | 332.74 | 1.061 (0.890–1.196) · unclear |
| vue | load | 225.76 | 206.21 | 1.095 (0.877–1.244) · unclear |
| vue | update | 132.72 | 119.26 | 1.113 (0.779–1.277) · unclear |
| vue | move | 135.81 | 130.70 | 1.039 (0.759–1.231) · unclear |
| vue | filter | 98.88 | 96.16 | 1.028 (0.826–1.296) · unclear |
| vue | restore | 142.91 | 144.48 | 0.989 (0.809–1.208) · unclear |
| svelte | load | 384.36 | 373.52 | 1.029 (0.954–1.100) · unclear |
| svelte | update | 40.77 | 39.07 | 1.043 (0.947–1.211) · unclear |
| svelte | move | 35.09 | 35.93 | 0.977 (0.897–1.099) · unclear |
| svelte | filter | 32.08 | 31.45 | 1.020 (0.962–1.089) · unclear |
| svelte | restore | 165.07 | 163.53 | 1.009 (0.977–1.070) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
