# Crowser 0.3.1-dev.16 compared with Blood and Chrome

Linux x64, independent Rust engine, Blood Browser 0.1.1 and Chrome for Testing 151.0.7922.108. The benchmarks use local inputs and a CPU-specific build. Portable packages use generic CPU flags.

## Correctness on the same inputs

A miss is a file or case the named reference passed and Crowser missed. The last two columns count those misses even when Crowser leads by total passes. A larger total alone cannot establish parity.

| Group | Cases | Crowser | Blood | Chrome | Missed vs Blood | Missed vs Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Functional](wpt/0.3.1-dev.16/RECHECK.md) | 21,686 | 16,628 | 14,866 | 18,723 | 1,526 | 3,125 |
| [Visual](wpt/0.3.1-dev.16/RECHECK.md) | 27,375 | 19,384 | 17,768 | 23,530 | 2,454 | 5,069 |
| [Crash](wpt/0.3.1-dev.16/RECHECK.md) | 1,682 | 1,682 | 1,682 | 1,639 | 0 | 0 |
| [IndexedDB](wpt/0.3.1-dev.16/indexed-db/README.md) | 829 | 803 | 630 | 821 | 5 | 19 |
| [Controller defaults](dev/0.3.1-dev.16-protocol.json) | 360 | 356 | 345 | 359 | 4 | 4 |
| [Controller with local files](dev/0.3.1-dev.16-protocol.json) | 360 | 359 | 345 | 359 | 1 | 1 |
| [Applications](js/0.3.1-dev.16/README.md#application-checks) | 92 | 92 | 91 | 91 | 0 | 0 |

The [50,743 selected WPT IDs](wpt/0.3.1-dev.16/SPRINT.md) comprise only the first three rows. Visual matches include white pairs. Crash checks measure completion within budget. The remaining groups are separate, and the two controller rows reuse the same cases. One application expects a WebGL-unavailable fallback. That case does not establish better graphics support.

## Speed on checked outputs

Counts are from Crowser’s perspective. A win or loss requires the entire paired 95% interval to favor one engine. Inconclusive results cannot establish a lead. Each repeat is a separate trial of the same operations.

| Workload | Reference | Rounds | Faster | Slower | Inconclusive | Unranked |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [Interactions](js/0.3.1-dev.16/README.md) | Blood | 24 | 2 | 2 | 5 | 0 |
| [Repeat](js/0.3.1-dev.16/REPEAT.md) | Blood | 48 | 3 | 2 | 4 | 0 |
| [Frameworks](js/0.3.1-dev.16/FRAMEWORKS.md) | Blood | 12 | 0 | 20 | 0 | 0 |
| [DevTools](dev/0.3.1-dev.16-cdp-latency.md) | Blood | 300 | 2 | 3 | 3 | 0 |
| [Interactions](js/0.3.1-dev.16/README.md) | Chrome | 24 | 5 | 3 | 1 | 0 |
| [Repeat](js/0.3.1-dev.16/REPEAT.md) | Chrome | 48 | 5 | 3 | 1 | 0 |
| [Frameworks](js/0.3.1-dev.16/FRAMEWORKS.md) | Chrome | 12 | 0 | 20 | 0 | 0 |
| [DevTools](dev/0.3.1-dev.16-cdp-latency.md) | Chrome | 300 | 8 | 0 | 0 | 0 |
| [CLI and HTTP](dev/0.3.1-dev.16.md) | Blood | 100 | 23 | 0 | 1 | 2 |
| [CLI and HTTP](dev/0.3.1-dev.16-repeat.md) | Blood | 1,000 | 24 | 0 | 0 | 2 |

The CLI and HTTP trials compare Crowser with Blood. The two PDF jobs produce different documents, so they stay unranked. No cross-suite average combines these measurements. The [sprint history](js/SPRINT.md) shows the earlier builds and the [direct comparison with 0.3.0](js/0.3.1-dev.16/PAIRED-0.3.0.md) measures the change in Crowser itself.

## Checks

Run `python3 -B bench/standings.py 0.3.1-dev.16 --check` after verifying the underlying [JavaScript](js/README.md), [WPT](../tests/wpt/README.md) and command-line reports. The [work log](../WORKLOG.md) records the superseded candidate, timeouts, retries and environment.
