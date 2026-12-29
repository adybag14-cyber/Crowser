# Paired framework timings for 0.3.1-dev.6 and 0.3.1-dev.7

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.6 ms | 0.3.1-dev.7 ms | Ratio and result for 0.3.1-dev.7 |
| --- | --- | ---: | ---: | --- |
| react | load | 400.44 | 376.97 | 1.062 (0.878–1.181) · unclear |
| react | update | 234.08 | 248.16 | 0.943 (0.893–1.077) · unclear |
| react | move | 323.44 | 332.09 | 0.974 (0.882–1.146) · unclear |
| react | filter | 167.11 | 138.75 | 1.204 (0.959–1.338) · unclear |
| react | restore | 309.36 | 283.45 | 1.091 (0.910–1.360) · unclear |
| preact | load | 301.70 | 303.60 | 0.994 (0.873–1.138) · unclear |
| preact | update | 193.71 | 212.97 | 0.910 (0.813–1.036) · unclear |
| preact | move | 336.18 | 338.17 | 0.994 (0.773–1.227) · unclear |
| preact | filter | 212.25 | 227.59 | 0.933 (0.762–1.094) · unclear |
| preact | restore | 337.52 | 335.10 | 1.007 (0.942–1.151) · unclear |
| vue | load | 220.79 | 220.14 | 1.003 (0.817–1.220) · unclear |
| vue | update | 106.73 | 124.34 | 0.858 (0.798–1.170) · unclear |
| vue | move | 123.61 | 132.41 | 0.933 (0.834–0.998) · slower |
| vue | filter | 92.51 | 100.86 | 0.917 (0.764–1.081) · unclear |
| vue | restore | 140.52 | 143.26 | 0.981 (0.876–1.073) · unclear |
| svelte | load | 318.79 | 315.24 | 1.011 (0.906–1.126) · unclear |
| svelte | update | 37.24 | 36.06 | 1.033 (0.832–1.216) · unclear |
| svelte | move | 33.90 | 30.40 | 1.115 (0.847–1.332) · unclear |
| svelte | filter | 29.96 | 30.97 | 0.968 (0.846–1.237) · unclear |
| svelte | restore | 146.84 | 142.85 | 1.028 (0.936–1.201) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
