# Crowser 0.3.2-dev.89 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.987 | 8.453 | 13.798 | 0.470 (0.409–0.553) · slower | 0.767 (0.730–0.932) · slower |
| Parse and lay out a 1,000-row template | 13.492 | 6.261 | 15.245 | 0.464 (0.404–0.556) · slower | 1.130 (1.041–1.299) · faster |
| Update 100 of 1,000 live rows | 3.177 | 2.801 | 5.060 | 0.882 (0.667–1.083) · unclear | 1.593 (1.240–1.800) · faster |
| Select and read 500 matching rows | 1.992 | 2.133 | 3.018 | 1.071 (0.950–1.252) · unclear | 1.515 (1.384–1.812) · faster |
| Dispatch 1,000 bubbling events | 9.660 | 8.081 | 6.114 | 0.837 (0.761–1.014) · unclear | 0.633 (0.599–0.780) · slower |
| Restyle and measure 1,000 rows | 5.228 | 3.705 | 11.960 | 0.709 (0.608–0.796) · slower | 2.288 (1.911–2.549) · faster |
| Parse and aggregate 10,000 objects | 10.136 | 18.308 | 5.149 | 1.806 (1.660–2.135) · faster | 0.508 (0.438–0.694) · slower |
| Build, filter and sort 10,000 records | 23.369 | 32.023 | 5.625 | 1.370 (1.214–1.501) · faster | 0.241 (0.214–0.280) · slower |
| Repaint and capture 300 tiles | 10.262 | 9.747 | 44.835 | 0.950 (0.855–1.069) · unclear | 4.369 (3.994–5.216) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 4 and inconclusive on 0.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.89 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 17.987 | 1.991 |
| Parse and lay out a 1,000-row template | 28.197 | 13.492 | 2.090 |
| Update 100 of 1,000 live rows | 11.861 | 3.177 | 3.733 |
| Select and read 500 matching rows | 3.290 | 1.992 | 1.652 |
| Dispatch 1,000 bubbling events | 18.621 | 9.660 | 1.928 |
| Restyle and measure 1,000 rows | 23.120 | 5.228 | 4.422 |
| Parse and aggregate 10,000 objects | 47.128 | 10.136 | 4.650 |
| Build, filter and sort 10,000 records | 55.778 | 23.369 | 2.387 |
| Repaint and capture 300 tiles | 18.274 | 10.262 | 1.781 |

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

- crowser · Crowser/0.3.2-dev.89 · SHA-256 `a320a12d7d6e4c04e1c926d14beab8dde147215a21a4d9b9b8331e71e78830f4`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
