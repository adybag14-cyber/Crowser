# Changes on the same WPT inventory

Crowser 0.3.2-dev.79 and 0.3.2 ran on the same 130,328 URLs. The subtest comparison uses each URL, exact name and duplicate occurrence in [Chrome run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864). Missing results, timeouts and skipped files remain misses. All Crowser and Blood results are local.

## Gains and losses

| Group | Earlier URLs | Later URLs | Gained | Lost | Earlier subtests | Later subtests | Gained | Lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 22,351 | 22,710 | 367 | 8 | 2,000,619 | 2,004,745 | 4,180 | 54 |
| Test262 | 53,394 | 53,478 | 84 | 0 | 53,393 | 53,477 | 84 | 0 |
| Visual | 20,379 | 20,446 | 93 | 26 | 0 | 0 | 0 | 0 |
| Crash | 2,281 | 2,281 | 0 | 0 | 0 | 0 | 0 | 0 |
| Print | 267 | 266 | 0 | 1 | 0 | 0 | 0 | 0 |
| WebDriver | 222 | 222 | 0 | 0 | 5,967 | 5,967 | 0 | 0 |
| Accessibility | 299 | 299 | 0 | 0 | 385 | 385 | 0 | 0 |
| All | 99,193 | 99,702 | 544 | 35 | 2,060,364 | 2,064,574 | 4,264 | 54 |

## Reporting coverage

The later build reported 2,947 additional names and stopped reporting 126 names from the fixed Chrome list. This includes changes in timeouts and test enumeration. Combined timeouts, skips and unavailable URL results changed from 3,181 to 3,109.

The two Crowser builds, Blood and Chrome all reported 1,891,713 identical subtests. On that common set, Crowser gained 1,196 passes and lost 14.

| Browser | Passed on the four-way intersection |
| --- | ---: |
| Crowser 0.3.2-dev.79 | 1,732,210 |
| Crowser 0.3.2 | 1,733,392 |
| Blood 0.1.12 | 1,692,193 |
| Chrome 159.0.8154.112 | 1,835,375 |

## Visual cross-check

Excluding every visual URL that passed with an all-white output from either the later Crowser or Blood leaves 20,098 passes for Crowser and 19,006 for Blood. This is a sensitivity check. The main report keeps the published criteria.

## Areas with the largest changes in passing subtests

| Area | Net URLs | Net subtests | Newly reported | No longer reported |
| --- | ---: | ---: | ---: | ---: |
| webaudio | +92 | +1,351 | 904 | 10 |
| css | +80 | +1,058 | 1,041 | 107 |
| referrer-policy | +232 | +868 | 0 | 0 |
| html | +0 | +749 | 819 | 8 |
| Test262/intl402 | +73 | +73 | 0 | 0 |
| mathml | +5 | +45 | 0 | 0 |
| mixed-content | +13 | +21 | 0 | 0 |
| svg | +0 | +11 | 0 | 0 |
| web-animations | +0 | +10 | 10 | 0 |
| Test262/staging | +9 | +9 | 9 | 0 |
| IndexedDB | +2 | +6 | 6 | 0 |
| service-workers | +0 | +5 | 0 | 0 |
| navigation-api | +2 | +3 | 0 | 0 |
| Test262/built-ins | +2 | +2 | 2 | 0 |
| fetch | -1 | -2 | 0 | 0 |
| client-hints | +1 | +1 | 0 | 0 |
| FileAPI | +0 | +0 | 0 | 0 |
| Test262/annexB | +0 | +0 | 0 | 0 |

[Changed URLs](changed.csv.gz) · [Full breakdown](changes.json)
