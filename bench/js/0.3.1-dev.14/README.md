# Crowser 0.3.1-dev.14 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 14.858 | 8.075 | 14.285 | 0.543 (0.482–0.676) · slower | 0.961 (0.876–1.072) · unclear |
| Parse and lay out a 1,000-row template | 10.998 | 7.189 | 14.865 | 0.654 (0.525–0.778) · slower | 1.352 (1.211–1.569) · faster |
| Update 100 of 1,000 live rows | 3.981 | 4.093 | 5.626 | 1.028 (0.890–1.198) · unclear | 1.413 (1.221–1.589) · faster |
| Select and read 500 matching rows | 1.843 | 1.849 | 2.722 | 1.003 (0.868–1.234) · unclear | 1.477 (1.330–1.720) · faster |
| Dispatch 1,000 bubbling events | 8.100 | 6.291 | 5.239 | 0.777 (0.574–0.938) · slower | 0.647 (0.538–0.792) · slower |
| Restyle and measure 1,000 rows | 4.220 | 3.052 | 10.422 | 0.723 (0.573–0.826) · slower | 2.469 (2.143–2.721) · faster |
| Parse and aggregate 10,000 objects | 12.137 | 17.139 | 5.019 | 1.412 (1.261–1.660) · faster | 0.414 (0.353–0.558) · slower |
| Build, filter and sort 10,000 records | 17.266 | 21.905 | 5.106 | 1.269 (1.153–1.468) · faster | 0.296 (0.246–0.348) · slower |
| Repaint and capture 300 tiles | 7.950 | 8.157 | 44.537 | 1.026 (0.891–1.266) · unclear | 5.602 (4.892–6.687) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 4 and inconclusive on 3.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.14 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 14.858 | 2.410 |
| Parse and lay out a 1,000-row template | 28.197 | 10.998 | 2.564 |
| Update 100 of 1,000 live rows | 11.861 | 3.981 | 2.979 |
| Select and read 500 matching rows | 3.290 | 1.843 | 1.785 |
| Dispatch 1,000 bubbling events | 18.621 | 8.100 | 2.299 |
| Restyle and measure 1,000 rows | 23.120 | 4.220 | 5.478 |
| Parse and aggregate 10,000 objects | 47.128 | 12.137 | 3.883 |
| Build, filter and sort 10,000 records | 55.778 | 17.266 | 3.230 |
| Repaint and capture 300 tiles | 18.274 | 7.950 | 2.299 |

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

- crowser · Crowser/0.3.1-dev.14 · SHA-256 `7528cd143ebaf9e2b214b33c55c189a6261adcfd53d4057b4086f0c5dd33cda8`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
