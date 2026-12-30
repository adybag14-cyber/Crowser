# Named WPT results for Crowser 0.3.2

The reference is [Chrome run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) on [WPT 9aa0ce3053](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b). The same **2,286,038 named checks** form the denominator for each browser. A match needs the same URL, name and occurrence number. Missing results receive zero credit. A passing check still counts on a page with other failing checks.

[All named outcomes](subtests.jsonl.gz) · [URL scores and limitations](README.md) · [Every URL](urls.csv.gz) · [Archive identity](subtests.json)

## Passes by group

| Group | Reference checks | Crowser 0.3.2 | Blood 0.1.12 | Chrome 159.0.8154.112 |
| --- | ---: | ---: | ---: | ---: |
| testharness | 2,220,602 | 2,004,745 | 1,641,529 | 2,157,780 |
| Test262 | 54,173 | 53,477 | 53,255 | 52,698 |
| Visual | 0 | — | — | — |
| Crash | 0 | — | — | — |
| Print | 0 | — | — | — |
| WebDriver | 10,878 | 5,967 | 10,104 | 10,216 |
| Accessibility | 385 | 385 | 0 | 333 |
| Total | 2,286,038 | 2,064,574 | 1,704,888 | 2,221,027 |

Screen and print references and crash tests have page outcomes only. A dash means the reference reported no named checks in that group.

## Reporting coverage

| Browser | Passes | Rate | Matched non-passes | Missing names | Other reported names |
| --- | ---: | ---: | ---: | ---: | ---: |
| Crowser 0.3.2 | 2,064,574 | 90.31% | 189,420 | 32,044 | 2,615 |
| Blood 0.1.12 | 1,704,888 | 74.58% | 202,987 | 378,163 | 3,198 |
| Chrome 159.0.8154.112 | 2,221,027 | 97.16% | 65,011 | 0 | 0 |

All three browsers reported 1,893,914 identical subtest identities. On that smaller set Crowser passed 1,735,355, Blood passed 1,693,745 and Chrome passed 1,837,552. The headline result keeps every Chrome name.

## Inspect a subtest

The gzip archive contains 96,494 JSON lines and 2,290,331 distinct subtest identities. Each line holds one URL with named outcomes from at least one browser. The union includes names observed only locally. The URL table contains the remaining pages, including visual references.

Each object contains `group`, `url` and `subtests`. The order inside each subtest array is `[name, occurrence, crowser, blood, chrome]`. Occurrence starts at one for each exact name within the URL. `null` means no report and differs from an explicit `NOTRUN`. Names with a null Chrome outcome are preserved outside the headline denominator.

Run the following from the repository root to search by URL or subtest name.

~~~sh
python3 tests/wpt/dashboard_subtests.py search bench/wpt/0.3.2/subtests.jsonl.gz 'font-style' --limit 10
~~~
