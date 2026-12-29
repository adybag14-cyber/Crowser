# Crowser 0.3.1-dev.7 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 21.237 | 9.331 | 16.763 | 0.439 (0.400–0.458) · slower | 0.789 (0.726–0.828) · slower |
| Parse and lay out a 1,000-row template | 17.339 | 8.531 | 16.823 | 0.492 (0.393–0.530) · slower | 0.970 (0.834–1.098) · unclear |
| Update 100 of 1,000 live rows | 4.569 | 3.439 | 5.125 | 0.753 (0.655–0.909) · slower | 1.122 (1.019–1.390) · faster |
| Select and read 500 matching rows | 1.681 | 1.658 | 2.380 | 0.986 (0.896–1.138) · unclear | 1.416 (1.312–1.693) · faster |
| Dispatch 1,000 bubbling events | 8.579 | 7.359 | 6.303 | 0.858 (0.685–0.979) · slower | 0.735 (0.574–0.905) · slower |
| Restyle and measure 1,000 rows | 4.062 | 3.271 | 10.084 | 0.805 (0.678–0.997) · slower | 2.482 (2.201–2.854) · faster |
| Parse and aggregate 10,000 objects | 12.772 | 18.160 | 5.427 | 1.422 (1.227–1.798) · faster | 0.425 (0.347–0.537) · slower |
| Build, filter and sort 10,000 records | 21.487 | 27.840 | 5.122 | 1.296 (1.175–1.487) · faster | 0.238 (0.213–0.304) · slower |
| Repaint and capture 300 tiles | 8.575 | 9.727 | 45.214 | 1.134 (0.910–1.329) · unclear | 5.273 (4.748–6.224) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 5 and inconclusive on 2.

Against Chrome, Crowser was faster on 4 of 9 operations, slower on 4 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.7 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 21.237 | 1.686 |
| Parse and lay out a 1,000-row template | 28.197 | 17.339 | 1.626 |
| Update 100 of 1,000 live rows | 11.861 | 4.569 | 2.596 |
| Select and read 500 matching rows | 3.290 | 1.681 | 1.957 |
| Dispatch 1,000 bubbling events | 18.621 | 8.579 | 2.171 |
| Restyle and measure 1,000 rows | 23.120 | 4.062 | 5.691 |
| Parse and aggregate 10,000 objects | 47.128 | 12.772 | 3.690 |
| Build, filter and sort 10,000 records | 55.778 | 21.487 | 2.596 |
| Repaint and capture 300 tiles | 18.274 | 8.575 | 2.131 |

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

- crowser · Crowser/0.3.1-dev.7 · SHA-256 `0b94e4ca011e22629f85af401170b1bb4486d605aac9050a942c421d06064406`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
