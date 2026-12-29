# Paired framework timings for 0.3.1-dev.10 and 0.3.1-dev.11

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1-dev.10 ms | 0.3.1-dev.11 ms | Ratio and result for 0.3.1-dev.11 |
| --- | --- | ---: | ---: | --- |
| react | load | 403.66 | 405.75 | 0.995 (0.873–1.179) · unclear |
| react | update | 226.05 | 226.90 | 0.996 (0.798–1.130) · unclear |
| react | move | 305.07 | 288.80 | 1.056 (0.856–1.217) · unclear |
| react | filter | 146.09 | 153.75 | 0.950 (0.784–1.020) · unclear |
| react | restore | 279.05 | 267.85 | 1.042 (0.910–1.124) · unclear |
| preact | load | 262.92 | 277.53 | 0.947 (0.874–1.089) · unclear |
| preact | update | 184.36 | 177.26 | 1.040 (0.897–1.237) · unclear |
| preact | move | 274.94 | 265.99 | 1.034 (0.870–1.292) · unclear |
| preact | filter | 176.48 | 173.01 | 1.020 (0.846–1.176) · unclear |
| preact | restore | 274.10 | 286.75 | 0.956 (0.875–1.035) · unclear |
| vue | load | 193.77 | 190.50 | 1.017 (0.826–1.123) · unclear |
| vue | update | 89.28 | 110.20 | 0.810 (0.748–1.079) · unclear |
| vue | move | 106.97 | 107.27 | 0.997 (0.804–1.101) · unclear |
| vue | filter | 79.63 | 77.12 | 1.033 (0.904–1.271) · unclear |
| vue | restore | 137.24 | 122.72 | 1.118 (0.964–1.408) · unclear |
| svelte | load | 290.93 | 281.28 | 1.034 (0.915–1.280) · unclear |
| svelte | update | 33.82 | 30.25 | 1.118 (1.012–1.308) · faster |
| svelte | move | 32.22 | 26.02 | 1.238 (1.024–1.457) · faster |
| svelte | filter | 24.20 | 21.32 | 1.135 (1.009–1.439) · faster |
| svelte | restore | 119.14 | 125.06 | 0.953 (0.893–1.054) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
