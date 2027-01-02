# Crowser 0.3.4 compared with Blood and Chrome

The [full comparison](wpt/0.3.4/README.md) uses every URL in [Chrome run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864). Crowser and Blood ran locally on Linux x64. The same two executable hashes appear in the application and WPT results. Portable downloads use generic CPU settings.

## Web Platform Tests

[Every subtest](wpt/0.3.4/subtests.jsonl.gz) · [URL data](wpt/0.3.4/urls.csv.gz) · [Explorer](wpt/0.3.4/explorer.html)

### Named checks

| Group | Total | Crowser | Blood 0.1.14 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 2,220,602 | 2,098,239 | 1,612,037 | 2,157,780 |
| Test262 | 54,173 | 53,466 | 53,249 | 52,698 |
| WebDriver | 10,878 | 10,169 | 10,103 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| Total | 2,286,038 | 2,162,259 | 1,675,389 | 2,221,027 |

### Complete URLs

| Group | Total | Crowser | Blood 0.1.14 | Chrome 159 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 41,914 | 24,004 | 21,159 | 34,931 |
| Test262 | 54,174 | 53,467 | 53,250 | 52,698 |
| Visual | 30,460 | 20,521 | 19,300 | 26,060 |
| Crash | 2,285 | 2,281 | 2,279 | 2,241 |
| Print | 467 | 265 | 227 | 419 |
| WebDriver | 727 | 489 | 521 | 548 |
| Accessibility | 301 | 299 | 0 | 251 |
| Total | 130,328 | 101,326 | 96,736 | 117,148 |

[Named results](wpt/0.3.4/SUBTESTS.md) match exact URL, name and duplicate occurrence. Missing checks earn zero. Of 1,877,524 names all three reported, Crowser passed 1,790,971, Blood 1,673,204 and Chrome 1,822,138. Visual, print and crash checks contribute only page scores.

Crowser missed 6,083 URLs that Blood passed and 19,463 that Chrome passed. The [inventory guide](wpt/dashboard/README.md) describes testdriver, transport and environment differences.

## Application checks and speed

The [three-browser trials](js/0.3.4/current/README.md) used local Chrome 151. The WebGL fallback expected by one application can fail when a browser provides WebGL. Times include protocol handling. A faster verdict requires the paired 95% interval to favor Crowser.

| Measurement | Crowser | Blood 0.1.14 | Chrome 151 |
| --- | ---: | ---: | ---: |
| Application checks passed | 92 / 92 | 91 / 92 | 91 / 92 |

| Measurement | Compared with | Faster | Slower | Inconclusive |
| --- | --- | ---: | ---: | ---: |
| Framework operations | Blood | 2 | 13 | 5 |
| Framework operations | Chrome | 1 | 17 | 2 |
| Other interactions | Blood | 5 | 0 | 4 |
| Other interactions | Chrome | 6 | 1 | 2 |

## Final process-tree memory

Median [proportional set size](js/0.3.4/current/PROCESS-MEMORY.md) in MiB across three fresh processes per workload and browser. Lower values use less memory.

| Task | Crowser | Blood 0.1.14 | Chrome 151 |
| --- | ---: | ---: | ---: |
| mount | 78.88 | 110.61 | 302.24 |
| template | 77.14 | 108.47 | 286.67 |
| react | 127.87 | 83.25 | 294.43 |
| preact | 128.74 | 82.64 | 304.81 |
| vue | 123.76 | 71.38 | 272.42 |
| svelte | 116.67 | 65.16 | 282.56 |

[URL and named gains and losses](wpt/0.3.4/CHANGES.md) · [Encoding sensitivity](wpt/0.3.4/ENCODING.md) · [CLI and HTTP](dev/0.3.4-cli-http.md) · [Release memory comparison](js/0.3.4/MEMORY.md)

[Paired releases](js/0.3.4/PAIRED.md) · [Other paired actions](js/0.3.4/PAIRED-INTERACTIONS.md) · [Earlier benchmark history](0.3.1-dev.16.md)

Run `python3 -B bench/standings.py 0.3.4 --check` to verify this summary. The [WPT guide](../tests/wpt/README.md#all-named-results-for-a-release) explains verification against the original browser archives.
