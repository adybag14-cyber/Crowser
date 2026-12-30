# Paired framework timings for 0.3.1 and 0.3.2

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1 ms | 0.3.2 ms | Ratio and result for 0.3.2 |
| --- | --- | ---: | ---: | --- |
| react | load | 391.04 | 320.71 | 1.219 (1.153–1.341) · faster |
| react | update | 245.53 | 143.78 | 1.708 (1.496–1.839) · faster |
| react | move | 310.32 | 219.54 | 1.413 (1.311–1.658) · faster |
| react | filter | 174.66 | 116.34 | 1.501 (1.290–1.608) · faster |
| react | restore | 274.85 | 209.50 | 1.312 (1.241–1.456) · faster |
| preact | load | 302.83 | 236.42 | 1.281 (1.165–1.451) · faster |
| preact | update | 194.86 | 132.72 | 1.468 (1.352–1.723) · faster |
| preact | move | 286.52 | 209.34 | 1.369 (1.183–1.608) · faster |
| preact | filter | 184.86 | 142.60 | 1.296 (1.154–1.516) · faster |
| preact | restore | 319.14 | 240.97 | 1.324 (1.179–1.433) · faster |
| vue | load | 198.60 | 177.91 | 1.116 (1.000–1.272) · unclear |
| vue | update | 117.85 | 97.01 | 1.215 (1.057–1.426) · faster |
| vue | move | 137.47 | 97.30 | 1.413 (1.198–1.566) · faster |
| vue | filter | 105.83 | 74.30 | 1.424 (1.153–1.622) · faster |
| vue | restore | 152.35 | 121.77 | 1.251 (1.078–1.473) · faster |
| svelte | load | 292.22 | 296.84 | 0.984 (0.877–1.291) · unclear |
| svelte | update | 32.15 | 20.28 | 1.585 (1.363–1.787) · faster |
| svelte | move | 30.68 | 28.09 | 1.092 (0.867–1.332) · unclear |
| svelte | filter | 26.35 | 21.58 | 1.221 (0.976–1.457) · unclear |
| svelte | restore | 139.91 | 117.85 | 1.187 (1.066–1.244) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
