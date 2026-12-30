# Paired framework timings for 0.3.2-dev.79 and 0.3.2-dev.89

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.79 ms | 0.3.2-dev.89 ms | Ratio and result for 0.3.2-dev.89 |
| --- | --- | ---: | ---: | --- |
| react | load | 423.11 | 405.77 | 1.043 (0.922–1.071) · unclear |
| react | update | 210.62 | 192.28 | 1.095 (1.012–1.160) · faster |
| react | move | 283.22 | 276.72 | 1.023 (0.932–1.112) · unclear |
| react | filter | 131.81 | 152.47 | 0.865 (0.799–0.905) · slower |
| react | restore | 289.19 | 273.91 | 1.056 (0.987–1.121) · unclear |
| preact | load | 258.79 | 280.80 | 0.922 (0.816–1.131) · unclear |
| preact | update | 164.33 | 154.43 | 1.064 (0.854–1.181) · unclear |
| preact | move | 224.48 | 228.43 | 0.983 (0.871–1.119) · unclear |
| preact | filter | 156.42 | 154.35 | 1.013 (0.850–1.093) · unclear |
| preact | restore | 252.83 | 259.71 | 0.973 (0.852–1.056) · unclear |
| vue | load | 177.25 | 187.26 | 0.947 (0.816–1.087) · unclear |
| vue | update | 87.21 | 86.85 | 1.004 (0.854–1.178) · unclear |
| vue | move | 106.06 | 99.21 | 1.069 (0.903–1.291) · unclear |
| vue | filter | 65.13 | 74.68 | 0.872 (0.817–0.938) · slower |
| vue | restore | 132.80 | 124.08 | 1.070 (0.957–1.181) · unclear |
| svelte | load | 303.10 | 294.28 | 1.030 (0.984–1.179) · unclear |
| svelte | update | 20.26 | 22.28 | 0.909 (0.736–1.031) · unclear |
| svelte | move | 32.01 | 28.36 | 1.129 (0.869–1.374) · unclear |
| svelte | filter | 23.66 | 25.13 | 0.941 (0.866–1.098) · unclear |
| svelte | restore | 111.81 | 134.28 | 0.833 (0.761–0.952) · slower |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
