# Named WPT results for Crowser 0.3.4

The reference is [Chrome run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on [WPT 9aa0ce3053](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b). The same **2,286,038 named checks** form the denominator for each browser. A match needs the same URL, name and occurrence number. Missing results receive zero credit. A passing check still counts on a page with other failing checks.

[All named outcomes](subtests.jsonl.gz) · [URL scores and limitations](README.md) · [Every URL](urls.csv.gz) · [Archive identity](subtests.json)

## Passes by group

| Group | Reference checks | Crowser 0.3.4 | Blood 0.1.14 | Chrome 159.0.8154.112 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 2,220,602 | 2,098,239 | 1,612,037 | 2,157,780 |
| Test262 | 54,173 | 53,466 | 53,249 | 52,698 |
| Visual | 0 | — | — | — |
| Crash | 0 | — | — | — |
| Print | 0 | — | — | — |
| WebDriver | 10,878 | 10,169 | 10,103 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| Total | 2,286,038 | 2,162,259 | 1,675,389 | 2,221,027 |

Screen and print references and crash tests have page outcomes only. A dash means the reference reported no named checks in that group.

## Reporting coverage

| Browser | Passes | Rate | Matched non-passes | Missing names | Other reported names |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.4 | 2,162,259 | 94.59% | 108,710 | 15,069 | 3,996 |
| Blood 0.1.14 | 1,675,389 | 73.29% | 205,599 | 405,050 | 3,192 |
| Chrome 159.0.8154.112 | 2,221,027 | 97.16% | 65,011 | 0 | 0 |

All three browsers reported 1,877,524 identical subtest identities. On that smaller set Crowser passed 1,790,971, Blood passed 1,673,204 and Chrome passed 1,822,138. The headline result keeps every Chrome name.

## Inspect a subtest

The gzip archive contains 96,494 JSON lines and 2,291,377 distinct subtest identities. Each line holds one URL with named outcomes from at least one browser. The union includes names observed only locally. The URL table contains the remaining pages, including visual references.

Each object contains `group`, `url` and `subtests`. The order inside each subtest array is `[name, occurrence, crowser, blood, chrome]`. Occurrence starts at one for each exact name within the URL. `null` means no report and differs from an explicit `NOTRUN`. Names with a null Chrome outcome are preserved outside the headline denominator.

Run the following from the repository root to search by URL or subtest name.

~~~sh
python3 tests/wpt/dashboard_subtests.py search bench/wpt/0.3.4/subtests.jsonl.gz 'font-style' --limit 10
~~~
