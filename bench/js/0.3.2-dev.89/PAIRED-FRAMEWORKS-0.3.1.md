# Paired framework timings for 0.3.1 and 0.3.2-dev.89

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.1 ms | 0.3.2-dev.89 ms | Ratio and result for 0.3.2-dev.89 |
| --- | --- | ---: | ---: | --- |
| react | load | 400.24 | 298.68 | 1.340 (1.210–1.462) · faster |
| react | update | 234.85 | 138.79 | 1.692 (1.432–2.019) · faster |
| react | move | 305.31 | 220.77 | 1.383 (1.204–1.494) · faster |
| react | filter | 161.46 | 128.63 | 1.255 (1.124–1.528) · faster |
| react | restore | 272.18 | 215.51 | 1.263 (1.123–1.396) · faster |
| preact | load | 302.49 | 245.36 | 1.233 (1.151–1.342) · faster |
| preact | update | 205.14 | 135.18 | 1.518 (1.265–1.812) · faster |
| preact | move | 307.92 | 200.30 | 1.537 (1.272–1.706) · faster |
| preact | filter | 202.87 | 140.18 | 1.447 (1.270–1.695) · faster |
| preact | restore | 321.49 | 246.06 | 1.307 (1.221–1.419) · faster |
| vue | load | 200.61 | 181.88 | 1.103 (0.998–1.224) · unclear |
| vue | update | 95.52 | 87.18 | 1.096 (0.999–1.228) · unclear |
| vue | move | 120.22 | 95.43 | 1.260 (1.158–1.400) · faster |
| vue | filter | 86.67 | 62.28 | 1.392 (1.276–1.524) · faster |
| vue | restore | 124.35 | 114.39 | 1.087 (0.920–1.272) · unclear |
| svelte | load | 290.07 | 261.43 | 1.110 (1.015–1.206) · faster |
| svelte | update | 32.73 | 20.27 | 1.615 (1.350–1.938) · faster |
| svelte | move | 30.25 | 28.04 | 1.079 (0.761–1.268) · unclear |
| svelte | filter | 25.17 | 20.89 | 1.204 (1.090–1.436) · faster |
| svelte | restore | 125.83 | 108.09 | 1.164 (1.071–1.324) · faster |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks-0.3.1.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
