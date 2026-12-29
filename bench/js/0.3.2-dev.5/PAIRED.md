# Paired framework timings for 0.3.2-dev.4 and 0.3.2-dev.5

One warmup and 12 measured rounds per framework, alternating which build ran first. Each pair used identical data in fresh contexts. The input sequence differs from the full three-browser comparison. Times are medians in milliseconds. The ratio is the older median divided by the newer median, with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.

| Framework | Operation | 0.3.2-dev.4 ms | 0.3.2-dev.5 ms | Ratio and result for 0.3.2-dev.5 |
| --- | --- | ---: | ---: | --- |
| react | load | 372.34 | 373.34 | 0.997 (0.887–1.059) · unclear |
| react | update | 206.08 | 220.32 | 0.935 (0.843–1.139) · unclear |
| react | move | 274.16 | 293.20 | 0.935 (0.812–1.061) · unclear |
| react | filter | 141.50 | 155.77 | 0.908 (0.809–1.131) · unclear |
| react | restore | 249.18 | 272.24 | 0.915 (0.826–1.006) · unclear |
| preact | load | 290.94 | 251.63 | 1.156 (1.054–1.232) · faster |
| preact | update | 174.73 | 190.60 | 0.917 (0.831–1.108) · unclear |
| preact | move | 284.14 | 269.02 | 1.056 (0.918–1.243) · unclear |
| preact | filter | 175.36 | 176.30 | 0.995 (0.839–1.098) · unclear |
| preact | restore | 282.78 | 295.84 | 0.956 (0.827–1.119) · unclear |
| vue | load | 197.67 | 179.57 | 1.101 (0.984–1.219) · unclear |
| vue | update | 99.54 | 104.17 | 0.956 (0.854–1.093) · unclear |
| vue | move | 111.79 | 114.83 | 0.974 (0.873–1.177) · unclear |
| vue | filter | 79.63 | 84.03 | 0.948 (0.737–1.091) · unclear |
| vue | restore | 124.65 | 127.95 | 0.974 (0.854–1.052) · unclear |
| svelte | load | 272.37 | 278.55 | 0.978 (0.845–1.163) · unclear |
| svelte | update | 30.84 | 30.86 | 1.000 (0.821–1.108) · unclear |
| svelte | move | 26.48 | 26.45 | 1.001 (0.925–1.240) · unclear |
| svelte | filter | 21.59 | 23.53 | 0.918 (0.832–1.055) · unclear |
| svelte | restore | 117.81 | 127.82 | 0.922 (0.861–1.055) · unclear |

The trial ran on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with v24.24.0 on linux. These results compare specific workloads on this machine. [Samples](paired-frameworks.json) · [Generator](../paired_builds.py) · [Three-browser study](FRAMEWORKS.md)
