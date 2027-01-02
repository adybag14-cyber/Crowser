# Choosing the collection budget

This exploratory study used [0.3.4-dev.4](https://github.com/adybag14-cyber/Crowser/commit/f1da3c894336324d7937040d1b2ad1ceeb219b07). The release adds later frame fixes and has fixed memory settings. Use the [release study](README.md) for its final timings and process memory.

Each row ran the 20 framework operations for six balanced rounds and one fresh process per memory workload. The time column sums Crowser’s 20 medians. The ratio is the geometric mean of Crowser time divided by Blood 0.1.14 time across those operations. Lower is better in both time columns. Final and peak PSS are averages across the six process trees. The trials ran in the order shown. Differences can include host variation.

| Young allocation MiB | Major floor MiB | Time ms | Relative time | Final PSS MiB | Peak PSS MiB |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 12 | 24 | 1676.17 | 1.140 | 107.9 | 120.6 |
| 16 | 32 | 1539.75 | 1.152 | 121.9 | 123.2 |
| 8 | 20 | 1713.46 | 1.233 | 101.8 | 111.3 |
| 20 | 32 | 1685.79 | 1.197 | 123.2 | 124.7 |

The release uses 12 and 24 MiB. That combination reduced average final memory relative to the previous 16 and 32 MiB settings while keeping similar relative speed. The older settings had the lowest sum of absolute times. The smallest allocation budget used the least memory but took longer. These figures cover process memory, including data outside the JavaScript heap.

[Samples](gc-samples.json.gz) · [Verifier](../heap_trials.py) · Executable SHA-256 `e4449db620fc72854d6da80501518bc367c751ab12801ee413a0759f64ff35bc`
