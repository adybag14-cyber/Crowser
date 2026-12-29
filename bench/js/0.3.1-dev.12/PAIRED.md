# Paired framework timings for 0.3.1-dev.11 and 0.3.1-dev.12

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.11 ms | 0.3.1-dev.12 ms | Ratio and result for 0.3.1-dev.12 |
| --- | --- | ---: | ---: | --- |
| react | load | 415.75 | 440.15 | 0.945 (0.860–1.056) · unclear |
| react | update | 241.10 | 257.34 | 0.937 (0.836–1.056) · unclear |
| react | move | 328.45 | 329.03 | 0.998 (0.892–1.118) · unclear |
| react | filter | 166.77 | 171.05 | 0.975 (0.792–1.026) · unclear |
| react | restore | 295.64 | 311.09 | 0.950 (0.893–1.091) · unclear |
| preact | load | 330.28 | 317.41 | 1.041 (0.881–1.142) · unclear |
| preact | update | 212.07 | 207.34 | 1.023 (0.895–1.203) · unclear |
| preact | move | 329.01 | 292.75 | 1.124 (0.896–1.353) · unclear |
| preact | filter | 177.57 | 214.69 | 0.827 (0.774–1.004) · unclear |
| preact | restore | 343.33 | 354.83 | 0.968 (0.761–1.096) · unclear |
| vue | load | 193.87 | 196.31 | 0.988 (0.767–1.112) · unclear |
| vue | update | 93.12 | 102.96 | 0.904 (0.707–1.147) · unclear |
| vue | move | 117.85 | 127.83 | 0.922 (0.767–1.074) · unclear |
| vue | filter | 90.90 | 96.97 | 0.937 (0.773–1.016) · unclear |
| vue | restore | 131.69 | 144.12 | 0.914 (0.834–1.051) · unclear |
| svelte | load | 328.98 | 320.84 | 1.025 (0.846–1.130) · unclear |
| svelte | update | 31.78 | 34.06 | 0.933 (0.774–1.042) · unclear |
| svelte | move | 29.81 | 31.28 | 0.953 (0.880–1.224) · unclear |
| svelte | filter | 27.41 | 27.91 | 0.982 (0.784–1.096) · unclear |
| svelte | restore | 132.62 | 140.21 | 0.946 (0.864–1.085) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
