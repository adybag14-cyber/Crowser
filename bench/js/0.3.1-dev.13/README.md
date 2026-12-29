# Crowser 0.3.1-dev.13 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 19.604 | 10.898 | 20.280 | 0.556 (0.513–0.643) · slower | 1.034 (0.893–1.178) · unclear |
| Parse and lay out a 1,000-row template | 12.858 | 8.201 | 17.773 | 0.638 (0.563–0.702) · slower | 1.382 (1.228–1.572) · faster |
| Update 100 of 1,000 live rows | 3.513 | 3.256 | 4.973 | 0.927 (0.849–1.074) · unclear | 1.416 (1.324–1.586) · faster |
| Select and read 500 matching rows | 1.750 | 1.823 | 2.631 | 1.042 (0.961–1.140) · unclear | 1.504 (1.337–1.733) · faster |
| Dispatch 1,000 bubbling events | 9.222 | 8.485 | 7.096 | 0.920 (0.834–1.020) · unclear | 0.769 (0.674–0.832) · slower |
| Restyle and measure 1,000 rows | 4.519 | 4.052 | 11.683 | 0.897 (0.687–1.059) · unclear | 2.585 (2.075–2.937) · faster |
| Parse and aggregate 10,000 objects | 15.338 | 23.286 | 5.931 | 1.518 (1.332–1.838) · faster | 0.387 (0.338–0.462) · slower |
| Build, filter and sort 10,000 records | 24.244 | 34.625 | 5.963 | 1.428 (1.288–1.563) · faster | 0.246 (0.210–0.300) · slower |
| Repaint and capture 300 tiles | 9.033 | 10.611 | 47.150 | 1.175 (0.947–1.344) · unclear | 5.220 (4.550–5.838) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 2 and inconclusive on 5.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.13 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 19.604 | 1.827 |
| Parse and lay out a 1,000-row template | 28.197 | 12.858 | 2.193 |
| Update 100 of 1,000 live rows | 11.861 | 3.513 | 3.377 |
| Select and read 500 matching rows | 3.290 | 1.750 | 1.881 |
| Dispatch 1,000 bubbling events | 18.621 | 9.222 | 2.019 |
| Restyle and measure 1,000 rows | 23.120 | 4.519 | 5.116 |
| Parse and aggregate 10,000 objects | 47.128 | 15.338 | 3.073 |
| Build, filter and sort 10,000 records | 55.778 | 24.244 | 2.301 |
| Repaint and capture 300 tiles | 18.274 | 9.033 | 2.023 |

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

- crowser · Crowser/0.3.1-dev.13 · SHA-256 `e34ed3323c5192cce732575860c99f5e40f75033db5a5e424cb84a1faedd2b82`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
