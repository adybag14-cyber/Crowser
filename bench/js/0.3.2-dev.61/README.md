# Crowser 0.3.2-dev.61 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 13.708 | 7.868 | 14.688 | 0.574 (0.493–0.627) · slower | 1.071 (0.961–1.209) · unclear |
| Parse and lay out a 1,000-row template | 11.890 | 6.760 | 15.727 | 0.569 (0.487–0.678) · slower | 1.323 (1.172–1.496) · faster |
| Update 100 of 1,000 live rows | 2.730 | 2.946 | 5.209 | 1.079 (0.847–1.415) · unclear | 1.908 (1.530–2.357) · faster |
| Select and read 500 matching rows | 1.490 | 1.610 | 2.406 | 1.080 (0.963–1.333) · unclear | 1.615 (1.377–1.985) · faster |
| Dispatch 1,000 bubbling events | 6.976 | 7.014 | 5.636 | 1.005 (0.758–1.216) · unclear | 0.808 (0.688–1.047) · unclear |
| Restyle and measure 1,000 rows | 3.396 | 3.417 | 10.747 | 1.006 (0.799–1.173) · unclear | 3.165 (2.486–3.470) · faster |
| Parse and aggregate 10,000 objects | 9.048 | 17.961 | 4.530 | 1.985 (1.596–2.165) · faster | 0.501 (0.422–0.601) · slower |
| Build, filter and sort 10,000 records | 17.564 | 24.784 | 5.041 | 1.411 (1.272–1.520) · faster | 0.287 (0.232–0.337) · slower |
| Repaint and capture 300 tiles | 8.920 | 7.477 | 44.996 | 0.838 (0.696–1.002) · unclear | 5.044 (4.174–5.549) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 2 and inconclusive on 5.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 2 and inconclusive on 2.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.61 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 13.708 | 2.613 |
| Parse and lay out a 1,000-row template | 28.197 | 11.890 | 2.372 |
| Update 100 of 1,000 live rows | 11.861 | 2.730 | 4.344 |
| Select and read 500 matching rows | 3.290 | 1.490 | 2.208 |
| Dispatch 1,000 bubbling events | 18.621 | 6.976 | 2.669 |
| Restyle and measure 1,000 rows | 23.120 | 3.396 | 6.808 |
| Parse and aggregate 10,000 objects | 47.128 | 9.048 | 5.209 |
| Build, filter and sort 10,000 records | 55.778 | 17.564 | 3.176 |
| Repaint and capture 300 tiles | 18.274 | 8.920 | 2.049 |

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

- crowser · Crowser/0.3.2-dev.61 · SHA-256 `15c86b5d2a075ddac0b1eb616d1856594e59a8839b81424366656e8fd09d8473`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
