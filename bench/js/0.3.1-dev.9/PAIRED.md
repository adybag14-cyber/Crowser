# Paired framework timings for 0.3.1-dev.8 and 0.3.1-dev.9

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.8 ms | 0.3.1-dev.9 ms | Ratio and result for 0.3.1-dev.9 |
| --- | --- | ---: | ---: | --- |
| react | load | 431.57 | 420.09 | 1.027 (0.945–1.107) · unclear |
| react | update | 239.92 | 217.65 | 1.102 (0.978–1.168) · unclear |
| react | move | 342.04 | 285.21 | 1.199 (0.975–1.288) · unclear |
| react | filter | 148.73 | 142.78 | 1.042 (0.923–1.166) · unclear |
| react | restore | 289.73 | 267.45 | 1.083 (0.917–1.234) · unclear |
| preact | load | 288.22 | 273.73 | 1.053 (0.905–1.179) · unclear |
| preact | update | 212.44 | 204.24 | 1.040 (0.933–1.213) · unclear |
| preact | move | 300.74 | 263.86 | 1.140 (1.034–1.313) · faster |
| preact | filter | 216.31 | 186.25 | 1.161 (0.990–1.400) · unclear |
| preact | restore | 335.45 | 294.58 | 1.139 (0.970–1.234) · unclear |
| vue | load | 205.35 | 200.22 | 1.026 (0.939–1.138) · unclear |
| vue | update | 102.99 | 102.38 | 1.006 (0.901–1.219) · unclear |
| vue | move | 110.91 | 125.14 | 0.886 (0.820–1.113) · unclear |
| vue | filter | 91.24 | 84.76 | 1.076 (0.901–1.179) · unclear |
| vue | restore | 136.00 | 137.62 | 0.988 (0.843–1.200) · unclear |
| svelte | load | 309.61 | 279.06 | 1.109 (0.990–1.268) · unclear |
| svelte | update | 37.01 | 34.28 | 1.079 (0.877–1.228) · unclear |
| svelte | move | 30.56 | 29.79 | 1.026 (0.856–1.162) · unclear |
| svelte | filter | 29.07 | 24.98 | 1.164 (0.992–1.399) · unclear |
| svelte | restore | 131.50 | 121.44 | 1.083 (1.011–1.202) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
