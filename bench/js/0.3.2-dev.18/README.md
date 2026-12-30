# Crowser 0.3.2-dev.18 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.182 | 10.046 | 15.283 | 0.621 (0.494–0.704) · slower | 0.944 (0.831–1.085) · unclear |
| Parse and lay out a 1,000-row template | 11.647 | 7.293 | 15.081 | 0.626 (0.560–0.727) · slower | 1.295 (1.185–1.492) · faster |
| Update 100 of 1,000 live rows | 2.640 | 2.941 | 5.472 | 1.114 (0.875–1.468) · unclear | 2.073 (1.538–2.430) · faster |
| Select and read 500 matching rows | 1.685 | 1.726 | 2.721 | 1.024 (0.826–1.340) · unclear | 1.615 (1.406–1.933) · faster |
| Dispatch 1,000 bubbling events | 7.906 | 5.293 | 4.769 | 0.669 (0.551–0.982) · slower | 0.603 (0.491–0.778) · slower |
| Restyle and measure 1,000 rows | 4.400 | 3.506 | 11.847 | 0.797 (0.719–1.033) · unclear | 2.693 (2.396–2.951) · faster |
| Parse and aggregate 10,000 objects | 11.028 | 16.521 | 4.735 | 1.498 (1.413–1.761) · faster | 0.429 (0.401–0.526) · slower |
| Build, filter and sort 10,000 records | 18.037 | 23.025 | 5.225 | 1.277 (1.172–1.377) · faster | 0.290 (0.245–0.349) · slower |
| Repaint and capture 300 tiles | 8.162 | 7.861 | 42.153 | 0.963 (0.778–1.145) · unclear | 5.165 (4.372–6.172) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.18 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 16.182 | 2.213 |
| Parse and lay out a 1,000-row template | 28.197 | 11.647 | 2.421 |
| Update 100 of 1,000 live rows | 11.861 | 2.640 | 4.494 |
| Select and read 500 matching rows | 3.290 | 1.685 | 1.952 |
| Dispatch 1,000 bubbling events | 18.621 | 7.906 | 2.355 |
| Restyle and measure 1,000 rows | 23.120 | 4.400 | 5.255 |
| Parse and aggregate 10,000 objects | 47.128 | 11.028 | 4.273 |
| Build, filter and sort 10,000 records | 55.778 | 18.037 | 3.092 |
| Repaint and capture 300 tiles | 18.274 | 8.162 | 2.239 |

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

- crowser · Crowser/0.3.2-dev.18 · SHA-256 `317669f2e15c0b00c2f39e75d185fd05a94d84064875090fba4a7692987ce25f`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
