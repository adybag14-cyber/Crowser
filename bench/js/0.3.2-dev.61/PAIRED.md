# Paired framework timings for 0.3.2-dev.60 and 0.3.2-dev.61

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.60 ms | 0.3.2-dev.61 ms | Ratio and result for 0.3.2-dev.61 |
| --- | --- | ---: | ---: | --- |
| react | load | 311.97 | 280.94 | 1.110 (1.001–1.273) · faster |
| react | update | 170.34 | 152.61 | 1.116 (0.950–1.392) · unclear |
| react | move | 220.13 | 202.43 | 1.087 (0.951–1.190) · unclear |
| react | filter | 113.67 | 93.19 | 1.220 (1.103–1.265) · faster |
| react | restore | 226.35 | 200.79 | 1.127 (1.013–1.281) · faster |
| preact | load | 238.70 | 213.54 | 1.118 (0.995–1.335) · unclear |
| preact | update | 150.85 | 150.38 | 1.003 (0.833–1.175) · unclear |
| preact | move | 215.44 | 206.66 | 1.042 (0.883–1.275) · unclear |
| preact | filter | 147.38 | 133.82 | 1.101 (0.935–1.273) · unclear |
| preact | restore | 238.80 | 217.69 | 1.097 (0.988–1.210) · unclear |
| vue | load | 173.00 | 146.75 | 1.179 (0.994–1.382) · unclear |
| vue | update | 78.30 | 81.64 | 0.959 (0.794–1.163) · unclear |
| vue | move | 100.69 | 104.02 | 0.968 (0.851–1.172) · unclear |
| vue | filter | 63.49 | 62.15 | 1.022 (0.880–1.128) · unclear |
| vue | restore | 119.56 | 105.93 | 1.129 (0.946–1.266) · unclear |
| svelte | load | 312.13 | 243.49 | 1.282 (1.119–1.322) · faster |
| svelte | update | 20.29 | 17.16 | 1.182 (1.005–1.495) · faster |
| svelte | move | 29.30 | 23.46 | 1.249 (1.097–1.473) · faster |
| svelte | filter | 24.02 | 20.67 | 1.162 (0.983–1.278) · unclear |
| svelte | restore | 105.52 | 97.72 | 1.080 (1.001–1.314) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
