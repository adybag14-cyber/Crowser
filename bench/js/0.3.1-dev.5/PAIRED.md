# Paired framework timings for 0.3.1-dev.4 and 0.3.1-dev.5

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.4 ms | 0.3.1-dev.5 ms | Ratio and result for 0.3.1-dev.5 |
| --- | --- | ---: | ---: | --- |
| react | load | 457.19 | 441.72 | 1.035 (0.890–1.127) · unclear |
| react | update | 286.31 | 255.47 | 1.121 (0.885–1.215) · unclear |
| react | move | 323.81 | 371.44 | 0.872 (0.788–1.036) · unclear |
| react | filter | 184.48 | 155.28 | 1.188 (0.992–1.314) · unclear |
| react | restore | 308.30 | 306.98 | 1.004 (0.907–1.082) · unclear |
| preact | load | 307.82 | 306.92 | 1.003 (0.919–1.091) · unclear |
| preact | update | 215.84 | 227.14 | 0.950 (0.818–1.014) · unclear |
| preact | move | 315.96 | 349.09 | 0.905 (0.853–1.039) · unclear |
| preact | filter | 207.05 | 218.10 | 0.949 (0.863–1.063) · unclear |
| preact | restore | 333.64 | 357.47 | 0.933 (0.921–0.994) · slower |
| vue | load | 227.76 | 219.34 | 1.038 (0.910–1.172) · unclear |
| vue | update | 117.38 | 122.99 | 0.954 (0.849–1.146) · unclear |
| vue | move | 131.37 | 128.79 | 1.020 (0.935–1.156) · unclear |
| vue | filter | 94.04 | 98.12 | 0.959 (0.870–1.119) · unclear |
| vue | restore | 147.66 | 151.42 | 0.975 (0.892–1.153) · unclear |
| svelte | load | 288.86 | 312.36 | 0.925 (0.850–1.125) · unclear |
| svelte | update | 37.39 | 33.13 | 1.129 (0.924–1.250) · unclear |
| svelte | move | 29.90 | 29.42 | 1.016 (0.791–1.148) · unclear |
| svelte | filter | 25.21 | 27.57 | 0.914 (0.764–1.084) · unclear |
| svelte | restore | 128.67 | 138.44 | 0.929 (0.868–1.091) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
