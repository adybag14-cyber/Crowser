# Paired framework timings for 0.3.1-dev.3 and 0.3.1-dev.4

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.3 ms | 0.3.1-dev.4 ms | Ratio and result for 0.3.1-dev.4 |
| --- | --- | ---: | ---: | --- |
| react | load | 465.04 | 482.02 | 0.965 (0.798–1.318) · unclear |
| react | update | 304.17 | 282.80 | 1.076 (0.797–1.308) · unclear |
| react | move | 349.47 | 344.22 | 1.015 (0.900–1.189) · unclear |
| react | filter | 189.20 | 180.48 | 1.048 (0.869–1.198) · unclear |
| react | restore | 349.10 | 317.61 | 1.099 (0.833–1.221) · unclear |
| preact | load | 320.33 | 312.74 | 1.024 (0.912–1.200) · unclear |
| preact | update | 222.80 | 225.56 | 0.988 (0.912–1.219) · unclear |
| preact | move | 335.58 | 331.50 | 1.012 (0.881–1.149) · unclear |
| preact | filter | 224.40 | 216.58 | 1.036 (0.892–1.081) · unclear |
| preact | restore | 372.87 | 364.30 | 1.024 (0.856–1.212) · unclear |
| vue | load | 235.69 | 217.95 | 1.081 (0.880–1.207) · unclear |
| vue | update | 126.24 | 114.59 | 1.102 (0.945–1.254) · unclear |
| vue | move | 137.06 | 145.30 | 0.943 (0.835–1.099) · unclear |
| vue | filter | 97.67 | 99.67 | 0.980 (0.885–1.005) · unclear |
| vue | restore | 149.98 | 161.96 | 0.926 (0.816–1.022) · unclear |
| svelte | load | 298.43 | 310.65 | 0.961 (0.889–1.070) · unclear |
| svelte | update | 39.51 | 35.03 | 1.128 (0.928–1.316) · unclear |
| svelte | move | 31.85 | 34.62 | 0.920 (0.807–1.098) · unclear |
| svelte | filter | 29.77 | 27.83 | 1.070 (0.915–1.470) · unclear |
| svelte | restore | 138.14 | 139.08 | 0.993 (0.870–1.122) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
