# Crowser 0.3.2-dev.79 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.616 | 8.392 | 13.483 | 0.476 (0.395–0.513) · slower | 0.765 (0.717–0.838) · slower |
| Parse and lay out a 1,000-row template | 13.130 | 7.484 | 15.130 | 0.570 (0.474–0.625) · slower | 1.152 (1.059–1.264) · faster |
| Update 100 of 1,000 live rows | 3.003 | 2.699 | 5.217 | 0.899 (0.792–1.082) · unclear | 1.737 (1.414–2.001) · faster |
| Select and read 500 matching rows | 1.440 | 1.812 | 2.608 | 1.258 (1.053–1.662) · faster | 1.811 (1.578–2.114) · faster |
| Dispatch 1,000 bubbling events | 8.597 | 7.311 | 6.607 | 0.850 (0.707–1.077) · unclear | 0.769 (0.641–0.873) · slower |
| Restyle and measure 1,000 rows | 4.485 | 3.737 | 10.792 | 0.833 (0.682–1.156) · unclear | 2.406 (1.968–3.242) · faster |
| Parse and aggregate 10,000 objects | 11.853 | 21.455 | 6.352 | 1.810 (1.622–2.007) · faster | 0.536 (0.468–0.614) · slower |
| Build, filter and sort 10,000 records | 22.851 | 32.251 | 6.465 | 1.411 (1.298–1.550) · faster | 0.283 (0.245–0.311) · slower |
| Repaint and capture 300 tiles | 7.075 | 8.516 | 45.101 | 1.204 (1.024–1.342) · faster | 6.374 (5.400–7.133) · faster |

Against Blood, Crowser was faster on 4 of 9 operations, slower on 2 and inconclusive on 3.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 4 and inconclusive on 0.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.79 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 17.616 | 2.033 |
| Parse and lay out a 1,000-row template | 28.197 | 13.130 | 2.148 |
| Update 100 of 1,000 live rows | 11.861 | 3.003 | 3.949 |
| Select and read 500 matching rows | 3.290 | 1.440 | 2.285 |
| Dispatch 1,000 bubbling events | 18.621 | 8.597 | 2.166 |
| Restyle and measure 1,000 rows | 23.120 | 4.485 | 5.155 |
| Parse and aggregate 10,000 objects | 47.128 | 11.853 | 3.976 |
| Build, filter and sort 10,000 records | 55.778 | 22.851 | 2.441 |
| Repaint and capture 300 tiles | 18.274 | 7.075 | 2.583 |

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 92/92 | None |
| [Blood](../0.3.0/blood-apps.json) | 91/92 | scene |
| [Chrome](../0.3.0/chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 9,013 of 9,015 executed variants, with 394 skipped. Against 0.3.0, 478 variants gained a pass and 0 lost one. The [script-mode results](test262.json.gz) cover only these selected directories.

## Executable identities

- crowser · Crowser/0.3.2-dev.79 · SHA-256 `4b6fd785b9ec62c6ccce6146154f7f9748741b50b8bf06607831f3328d65520f`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
