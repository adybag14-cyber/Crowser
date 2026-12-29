# Crowser 0.3.1-dev.4 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 22.992 | 8.902 | 15.846 | 0.387 (0.340–0.469) · slower | 0.689 (0.619–0.787) · slower |
| Parse and lay out a 1,000-row template | 14.663 | 6.063 | 14.194 | 0.413 (0.321–0.489) · slower | 0.968 (0.812–1.094) · unclear |
| Update 100 of 1,000 live rows | 10.025 | 2.852 | 5.196 | 0.284 (0.264–0.323) · slower | 0.518 (0.437–0.614) · slower |
| Select and read 500 matching rows | 2.085 | 1.620 | 2.572 | 0.777 (0.613–1.017) · unclear | 1.234 (0.919–1.686) · unclear |
| Dispatch 1,000 bubbling events | 8.279 | 5.399 | 4.969 | 0.652 (0.502–1.001) · unclear | 0.600 (0.514–0.849) · slower |
| Restyle and measure 1,000 rows | 9.032 | 3.032 | 10.266 | 0.336 (0.262–0.393) · slower | 1.137 (0.997–1.268) · unclear |
| Parse and aggregate 10,000 objects | 10.619 | 15.077 | 4.814 | 1.420 (1.296–1.664) · faster | 0.453 (0.403–0.582) · slower |
| Build, filter and sort 10,000 records | 17.906 | 22.237 | 4.983 | 1.242 (1.119–1.391) · faster | 0.278 (0.240–0.319) · slower |
| Repaint and capture 300 tiles | 8.509 | 6.808 | 44.550 | 0.800 (0.745–0.989) · slower | 5.235 (4.907–6.324) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 5 and inconclusive on 2.

Against Chrome, Crowser was faster on 1 of 9 operations, slower on 5 and inconclusive on 3.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.4 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 22.992 | 1.558 |
| Parse and lay out a 1,000-row template | 28.197 | 14.663 | 1.923 |
| Update 100 of 1,000 live rows | 11.861 | 10.025 | 1.183 |
| Select and read 500 matching rows | 3.290 | 2.085 | 1.578 |
| Dispatch 1,000 bubbling events | 18.621 | 8.279 | 2.249 |
| Restyle and measure 1,000 rows | 23.120 | 9.032 | 2.560 |
| Parse and aggregate 10,000 objects | 47.128 | 10.619 | 4.438 |
| Build, filter and sort 10,000 records | 55.778 | 17.906 | 3.115 |
| Repaint and capture 300 tiles | 18.274 | 8.509 | 2.148 |

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 92/92 | None |
| [Blood](../0.3.0/blood-apps.json) | 91/92 | scene |
| [Chrome](../0.3.0/chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 8,537 of 9,015 executed variants, with 394 skipped. Against 0.3.0, 2 variants gained a pass and 0 lost one. The [script-mode results](test262.json.gz) cover only these selected directories.

## Executable identities

- crowser · Crowser/0.3.1-dev.4 · SHA-256 `5a94c59d2bf876bf763395e44405a15ceeb947cba28e8159a673299da7323c99`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
