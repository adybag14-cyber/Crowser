# Paired framework timings for 0.3.2-dev.60 and 0.3.2-dev.79

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.60 ms | 0.3.2-dev.79 ms | Ratio and result for 0.3.2-dev.79 |
| --- | --- | ---: | ---: | --- |
| react | load | 381.24 | 402.89 | 0.946 (0.844–1.044) · unclear |
| react | update | 203.84 | 200.25 | 1.018 (0.885–1.221) · unclear |
| react | move | 245.57 | 293.79 | 0.836 (0.773–1.012) · unclear |
| react | filter | 133.70 | 129.17 | 1.035 (0.914–1.152) · unclear |
| react | restore | 270.54 | 273.93 | 0.988 (0.889–1.194) · unclear |
| preact | load | 302.09 | 276.21 | 1.094 (0.967–1.171) · unclear |
| preact | update | 188.55 | 177.73 | 1.061 (0.983–1.164) · unclear |
| preact | move | 254.68 | 259.75 | 0.980 (0.879–1.183) · unclear |
| preact | filter | 181.85 | 170.26 | 1.068 (0.980–1.255) · unclear |
| preact | restore | 296.94 | 261.27 | 1.137 (1.020–1.240) · faster |
| vue | load | 211.71 | 223.73 | 0.946 (0.868–1.018) · unclear |
| vue | update | 98.34 | 107.49 | 0.915 (0.896–1.005) · unclear |
| vue | move | 129.14 | 134.86 | 0.958 (0.862–1.060) · unclear |
| vue | filter | 88.53 | 84.74 | 1.045 (0.995–1.101) · unclear |
| vue | restore | 159.94 | 150.99 | 1.059 (0.956–1.099) · unclear |
| svelte | load | 327.33 | 346.20 | 0.945 (0.908–0.970) · slower |
| svelte | update | 23.27 | 24.26 | 0.959 (0.834–1.084) · unclear |
| svelte | move | 33.69 | 35.20 | 0.957 (0.868–1.069) · unclear |
| svelte | filter | 27.32 | 25.91 | 1.054 (0.960–1.173) · unclear |
| svelte | restore | 124.62 | 123.02 | 1.013 (0.948–1.052) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
