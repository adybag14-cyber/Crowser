# Paired framework timings for 0.3.2-dev.39 and 0.3.2-dev.43

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.39 ms | 0.3.2-dev.43 ms | Ratio and result for 0.3.2-dev.43 |
| --- | --- | ---: | ---: | --- |
| react | load | 330.07 | 320.09 | 1.031 (0.963–1.136) · unclear |
| react | update | 186.13 | 176.07 | 1.057 (0.961–1.135) · unclear |
| react | move | 238.64 | 229.35 | 1.041 (0.950–1.130) · unclear |
| react | filter | 117.24 | 111.77 | 1.049 (0.950–1.185) · unclear |
| react | restore | 234.69 | 214.19 | 1.096 (0.983–1.121) · unclear |
| preact | load | 225.93 | 228.30 | 0.990 (0.868–1.109) · unclear |
| preact | update | 148.93 | 154.32 | 0.965 (0.793–1.066) · unclear |
| preact | move | 235.64 | 223.14 | 1.056 (0.818–1.208) · unclear |
| preact | filter | 149.38 | 147.72 | 1.011 (0.839–1.119) · unclear |
| preact | restore | 246.56 | 255.43 | 0.965 (0.815–1.103) · unclear |
| vue | load | 167.34 | 159.76 | 1.047 (0.922–1.248) · unclear |
| vue | update | 86.19 | 82.54 | 1.044 (0.871–1.328) · unclear |
| vue | move | 100.02 | 105.61 | 0.947 (0.824–1.155) · unclear |
| vue | filter | 72.88 | 66.66 | 1.093 (0.937–1.143) · unclear |
| vue | restore | 133.44 | 120.31 | 1.109 (0.875–1.302) · unclear |
| svelte | load | 290.62 | 261.37 | 1.112 (0.942–1.217) · unclear |
| svelte | update | 27.41 | 18.85 | 1.454 (1.255–1.922) · faster |
| svelte | move | 23.78 | 24.29 | 0.979 (0.773–1.316) · unclear |
| svelte | filter | 22.36 | 22.26 | 1.004 (0.917–1.106) · unclear |
| svelte | restore | 93.54 | 110.44 | 0.847 (0.752–1.174) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
