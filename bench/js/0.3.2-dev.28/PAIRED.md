# Paired framework timings for 0.3.2-dev.18 and 0.3.2-dev.28

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.18 ms | 0.3.2-dev.28 ms | Ratio and result for 0.3.2-dev.28 |
| --- | --- | ---: | ---: | --- |
| react | load | 395.19 | 392.26 | 1.007 (0.913–1.072) · unclear |
| react | update | 220.83 | 209.90 | 1.052 (0.931–1.192) · unclear |
| react | move | 310.26 | 255.01 | 1.217 (1.103–1.318) · faster |
| react | filter | 155.92 | 144.10 | 1.082 (0.907–1.261) · unclear |
| react | restore | 265.36 | 246.74 | 1.075 (0.975–1.276) · unclear |
| preact | load | 295.62 | 260.51 | 1.135 (1.000–1.263) · faster |
| preact | update | 183.94 | 184.06 | 0.999 (0.830–1.108) · unclear |
| preact | move | 287.01 | 237.95 | 1.206 (1.050–1.403) · faster |
| preact | filter | 200.58 | 177.92 | 1.127 (0.953–1.276) · unclear |
| preact | restore | 284.09 | 285.69 | 0.994 (0.932–1.116) · unclear |
| vue | load | 203.29 | 171.41 | 1.186 (1.056–1.241) · faster |
| vue | update | 113.25 | 92.73 | 1.221 (0.984–1.386) · unclear |
| vue | move | 118.60 | 113.15 | 1.048 (0.889–1.254) · unclear |
| vue | filter | 84.65 | 78.58 | 1.077 (0.906–1.196) · unclear |
| vue | restore | 132.07 | 122.33 | 1.080 (0.953–1.369) · unclear |
| svelte | load | 274.68 | 260.87 | 1.053 (0.943–1.163) · unclear |
| svelte | update | 29.66 | 32.30 | 0.918 (0.831–1.063) · unclear |
| svelte | move | 26.17 | 27.36 | 0.956 (0.783–1.347) · unclear |
| svelte | filter | 23.68 | 23.19 | 1.021 (0.868–1.269) · unclear |
| svelte | restore | 127.97 | 114.61 | 1.117 (1.018–1.267) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
