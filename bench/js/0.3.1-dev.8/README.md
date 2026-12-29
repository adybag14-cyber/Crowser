# Crowser 0.3.1-dev.8 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 22.405 | 10.978 | 19.051 | 0.490 (0.442–0.518) · slower | 0.850 (0.770–0.897) · slower |
| Parse and lay out a 1,000-row template | 15.392 | 7.418 | 17.089 | 0.482 (0.432–0.538) · slower | 1.110 (0.928–1.225) · unclear |
| Update 100 of 1,000 live rows | 4.978 | 3.569 | 5.133 | 0.717 (0.656–0.851) · slower | 1.031 (0.932–1.263) · unclear |
| Select and read 500 matching rows | 2.001 | 2.057 | 2.665 | 1.028 (0.864–1.122) · unclear | 1.332 (1.099–1.510) · faster |
| Dispatch 1,000 bubbling events | 10.577 | 8.470 | 7.188 | 0.801 (0.724–0.884) · slower | 0.680 (0.589–0.738) · slower |
| Restyle and measure 1,000 rows | 4.891 | 4.214 | 11.658 | 0.862 (0.793–1.000) · unclear | 2.384 (2.241–2.667) · faster |
| Parse and aggregate 10,000 objects | 12.722 | 20.941 | 5.254 | 1.646 (1.372–1.863) · faster | 0.413 (0.350–0.489) · slower |
| Build, filter and sort 10,000 records | 21.208 | 27.507 | 5.653 | 1.297 (1.117–1.405) · faster | 0.267 (0.227–0.311) · slower |
| Repaint and capture 300 tiles | 9.319 | 9.581 | 43.506 | 1.028 (0.909–1.142) · unclear | 4.668 (4.223–5.163) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 4 and inconclusive on 3.

Against Chrome, Crowser was faster on 3 of 9 operations, slower on 4 and inconclusive on 2.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.8 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 22.405 | 1.598 |
| Parse and lay out a 1,000-row template | 28.197 | 15.392 | 1.832 |
| Update 100 of 1,000 live rows | 11.861 | 4.978 | 2.383 |
| Select and read 500 matching rows | 3.290 | 2.001 | 1.644 |
| Dispatch 1,000 bubbling events | 18.621 | 10.577 | 1.761 |
| Restyle and measure 1,000 rows | 23.120 | 4.891 | 4.727 |
| Parse and aggregate 10,000 objects | 47.128 | 12.722 | 3.704 |
| Build, filter and sort 10,000 records | 55.778 | 21.208 | 2.630 |
| Repaint and capture 300 tiles | 18.274 | 9.319 | 1.961 |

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

- crowser · Crowser/0.3.1-dev.8 · SHA-256 `2b1567d570beb2558b55d7ee6926d65d206e57aa4d9648df65e7e45b60d7be64`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
