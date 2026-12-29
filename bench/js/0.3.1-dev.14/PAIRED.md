# Paired framework timings for 0.3.1-dev.13 and 0.3.1-dev.14

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.13 ms | 0.3.1-dev.14 ms | Ratio and result for 0.3.1-dev.14 |
| --- | --- | ---: | ---: | --- |
| react | load | 418.43 | 398.33 | 1.050 (1.001–1.202) · faster |
| react | update | 237.34 | 234.96 | 1.010 (0.945–1.173) · unclear |
| react | move | 315.80 | 317.80 | 0.994 (0.804–1.058) · unclear |
| react | filter | 168.71 | 167.72 | 1.006 (0.864–1.113) · unclear |
| react | restore | 288.22 | 310.55 | 0.928 (0.837–1.056) · unclear |
| preact | load | 269.31 | 293.69 | 0.917 (0.863–1.021) · unclear |
| preact | update | 186.90 | 194.04 | 0.963 (0.838–1.050) · unclear |
| preact | move | 271.80 | 285.69 | 0.951 (0.848–1.128) · unclear |
| preact | filter | 198.50 | 211.58 | 0.938 (0.854–1.101) · unclear |
| preact | restore | 307.63 | 318.37 | 0.966 (0.916–1.069) · unclear |
| vue | load | 190.21 | 207.46 | 0.917 (0.808–1.081) · unclear |
| vue | update | 116.61 | 120.36 | 0.969 (0.780–1.050) · unclear |
| vue | move | 113.52 | 127.05 | 0.893 (0.768–1.095) · unclear |
| vue | filter | 93.70 | 94.84 | 0.988 (0.852–1.189) · unclear |
| vue | restore | 144.58 | 134.06 | 1.078 (0.858–1.123) · unclear |
| svelte | load | 269.42 | 273.95 | 0.983 (0.879–1.068) · unclear |
| svelte | update | 33.35 | 31.59 | 1.056 (0.912–1.216) · unclear |
| svelte | move | 27.07 | 25.92 | 1.044 (0.834–1.213) · unclear |
| svelte | filter | 26.98 | 27.84 | 0.969 (0.798–1.274) · unclear |
| svelte | restore | 127.44 | 128.58 | 0.991 (0.884–1.216) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
