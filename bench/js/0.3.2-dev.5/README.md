# Crowser 0.3.2-dev.5 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 13.589 | 8.092 | 13.413 | 0.595 (0.489–0.665) · slower | 0.987 (0.851–1.020) · unclear |
| Parse and lay out a 1,000-row template | 12.456 | 7.706 | 17.121 | 0.619 (0.527–0.715) · slower | 1.374 (1.159–1.472) · faster |
| Update 100 of 1,000 live rows | 3.111 | 3.083 | 5.031 | 0.991 (0.707–1.393) · unclear | 1.618 (1.214–2.274) · faster |
| Select and read 500 matching rows | 1.616 | 2.069 | 2.698 | 1.280 (1.021–1.551) · faster | 1.669 (1.463–2.002) · faster |
| Dispatch 1,000 bubbling events | 7.296 | 6.520 | 4.823 | 0.894 (0.569–1.314) · unclear | 0.661 (0.521–0.796) · slower |
| Restyle and measure 1,000 rows | 3.592 | 3.324 | 9.886 | 0.925 (0.704–1.209) · unclear | 2.752 (2.203–3.282) · faster |
| Parse and aggregate 10,000 objects | 12.464 | 21.459 | 5.644 | 1.722 (1.532–1.978) · faster | 0.453 (0.400–0.521) · slower |
| Build, filter and sort 10,000 records | 18.339 | 25.703 | 5.811 | 1.402 (1.288–1.523) · faster | 0.317 (0.282–0.359) · slower |
| Repaint and capture 300 tiles | 8.021 | 8.178 | 43.821 | 1.020 (0.839–1.237) · unclear | 5.463 (5.111–5.821) · faster |

Against Blood, Crowser was faster on 3 of 9 operations, slower on 2 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.5 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 13.589 | 2.635 |
| Parse and lay out a 1,000-row template | 28.197 | 12.456 | 2.264 |
| Update 100 of 1,000 live rows | 11.861 | 3.111 | 3.813 |
| Select and read 500 matching rows | 3.290 | 1.616 | 2.036 |
| Dispatch 1,000 bubbling events | 18.621 | 7.296 | 2.552 |
| Restyle and measure 1,000 rows | 23.120 | 3.592 | 6.437 |
| Parse and aggregate 10,000 objects | 47.128 | 12.464 | 3.781 |
| Build, filter and sort 10,000 records | 55.778 | 18.339 | 3.041 |
| Repaint and capture 300 tiles | 18.274 | 8.021 | 2.278 |

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 92/92 | None |
| [Blood](../0.3.0/blood-apps.json) | 91/92 | scene |
| [Chrome](../0.3.0/chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 9,009 of 9,015 executed variants, with 394 skipped. Against 0.3.0, 474 variants gained a pass and 0 lost one. The [script-mode results](test262.json.gz) cover only these selected directories.

## Executable identities

- crowser · Crowser/0.3.2-dev.5 · SHA-256 `56154aa3b59dd42e09a64f76d4c3c9f2a5f9a9a73233b0edcc6e3edd50f363a6`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
