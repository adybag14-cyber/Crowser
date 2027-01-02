# Crowser 0.3.3 compared with Blood and Chrome

Crowser and Blood 0.1.12 ran locally on the same Linux x64 host. The [full WPT comparison](wpt/0.3.3/README.md) uses all seven groups in [Chrome run 5112853464612864](wpt/dashboard/README.md).

| Measure | Total | Crowser 0.3.3 | Blood 0.1.12 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| Named checks passed | 2,286,038 | 2,159,143 | 2,019,385 | 2,221,027 |
| Complete URLs passed | 130,328 | 101,221 | 97,207 | 117,148 |

Crowser gained 94,569 named passes and 1,519 complete URLs over 0.3.2. It missed 6,250 URLs that Blood passed and 19,551 that Chrome passed.

[Named results](wpt/0.3.3/SUBTESTS.md) · [URL data](wpt/0.3.3/urls.csv.gz) · [Run metadata](wpt/0.3.3/comparison.json) · [Offline explorer](wpt/0.3.3/explorer.html) · [Matching subtest archive](wpt/0.3.3/subtests.jsonl.gz)

In [paired performance tests](../README.md#javascript-rendering-and-memory), the native 0.3.3 fat-LTO build was faster than 0.3.2 glibc on all 20 framework operations. The separate comparison with **Blood 0.1.14** gave Crowser 23 wins and one tie across 24 comparable CLI and HTTP jobs, 6 wins in 9 heavy interactions and 1 win in 20 framework tasks.

<details>
<summary>Historical 0.3.2 results and memory measurements</summary>

The verification command below checks the complete benchmark README at [the 0.3.2 release commit](https://github.com/adybag14-cyber/Crowser/tree/23b2f0f3920b19f13a2291154015513b95ece7c7). Run it from that checkout.

# Crowser 0.3.2 compared with Blood and Chrome

The [full comparison](wpt/0.3.2/README.md) uses every URL in [Chrome run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864). Crowser and Blood ran locally on Linux x64. The same two executable hashes appear in the application and WPT results. Portable downloads use generic CPU settings.

## Web Platform Tests

[Every subtest](wpt/0.3.2/subtests.jsonl.gz) · [URL data](wpt/0.3.2/urls.csv.gz) · [Explorer](wpt/0.3.2/explorer.html)

### Named checks

| Group | Total | Crowser | Blood 0.1.12 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 2,220,602 | 2,004,745 | 1,641,529 | 2,157,780 |
| Test262 | 54,173 | 53,477 | 53,255 | 52,698 |
| WebDriver | 10,878 | 5,967 | 10,104 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| Total | 2,286,038 | 2,064,574 | 1,704,888 | 2,221,027 |

### Complete URLs

| Group | Total | Crowser | Blood 0.1.12 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 22,710 | 21,123 | 34,931 |
| Test262 | 54,174 | 53,478 | 53,256 | 52,698 |
| Visual | 30,460 | 20,446 | 19,320 | 26,060 |
| Crash | 2,285 | 2,281 | 2,283 | 2,241 |
| Print | 467 | 266 | 227 | 419 |
| WebDriver | 727 | 222 | 522 | 548 |
| Accessibility | 301 | 299 | 0 | 251 |
| Total | 130,328 | 99,702 | 96,731 | 117,148 |

[Named results](wpt/0.3.2/SUBTESTS.md) match exact URL, name and duplicate occurrence. Missing checks earn zero. Of 1,893,914 names all three reported, Crowser passed 1,735,355, Blood 1,693,745 and Chrome 1,837,552. Visual, print and crash checks contribute only page scores.

Crowser missed 6,794 URLs that Blood passed and 20,802 that Chrome passed. The [inventory guide](wpt/dashboard/README.md) describes testdriver, transport and environment differences.

## Application checks and speed

The [three-browser trials](js/0.3.2/current/README.md) used local Chrome 151. The WebGL fallback expected by one application can fail when a browser provides WebGL. Times include protocol handling. A faster verdict requires the paired 95% interval to favor Crowser.

| Measurement | Crowser | Blood 0.1.12 | Chrome 151 |
| --- | ---: | ---: | ---: |
| Application checks passed | 92 / 92 | 91 / 92 | 91 / 92 |

| Measurement | Compared with | Faster | Slower | Inconclusive |
| --- | --- | ---: | ---: | ---: |
| Framework operations | Blood | 0 | 20 | 0 |
| Framework operations | Chrome | 0 | 20 | 0 |
| Other interactions | Blood | 2 | 4 | 3 |
| Other interactions | Chrome | 5 | 4 | 0 |

## Final process-tree memory

Median [proportional set size](js/0.3.2/current/PROCESS-MEMORY.md) in MiB across three fresh processes per workload and browser. Lower values use less memory.

| Task | Crowser | Blood 0.1.12 | Chrome 151 |
| --- | ---: | ---: | ---: |
| mount | 90.47 | 116.67 | 286.53 |
| template | 72.66 | 108.99 | 284.55 |
| react | 105.91 | 86.74 | 291.67 |
| preact | 98.85 | 79.29 | 292.77 |
| vue | 93.37 | 83.72 | 271.04 |
| svelte | 100.47 | 66.38 | 277.67 |

[Paired releases](js/0.3.2/PAIRED.md) · [Other paired actions](js/0.3.2/PAIRED-INTERACTIONS.md) · [Earlier benchmark history](0.3.1-dev.16.md)

Run `python3 -B bench/standings.py 0.3.2 --check` to verify this summary. The [WPT guide](../tests/wpt/README.md#all-named-results-for-a-release) explains verification against the original browser archives.

</details>
