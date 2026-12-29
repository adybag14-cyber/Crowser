# Crowser 0.3.1-dev.1 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 39.919 | 10.221 | 16.129 | 0.256 (0.233–0.285) · slower | 0.404 (0.354–0.438) · slower |
| Parse and lay out a 1,000-row template | 25.936 | 6.113 | 15.483 | 0.236 (0.216–0.287) · slower | 0.597 (0.554–0.660) · slower |
| Update 100 of 1,000 live rows | 10.522 | 3.028 | 5.304 | 0.288 (0.230–0.397) · slower | 0.504 (0.430–0.565) · slower |
| Select and read 500 matching rows | 2.342 | 1.767 | 2.889 | 0.754 (0.596–0.834) · slower | 1.233 (1.020–1.370) · faster |
| Dispatch 1,000 bubbling events | 12.801 | 6.052 | 5.147 | 0.473 (0.359–0.558) · slower | 0.402 (0.344–0.501) · slower |
| Restyle and measure 1,000 rows | 10.779 | 3.980 | 9.381 | 0.369 (0.308–0.451) · slower | 0.870 (0.757–1.004) · unclear |
| Parse and aggregate 10,000 objects | 11.037 | 15.731 | 4.384 | 1.425 (1.225–1.637) · faster | 0.397 (0.335–0.492) · slower |
| Build, filter and sort 10,000 records | 50.783 | 22.544 | 4.856 | 0.444 (0.415–0.499) · slower | 0.096 (0.089–0.127) · slower |
| Repaint and capture 300 tiles | 15.596 | 8.115 | 41.505 | 0.520 (0.400–0.606) · slower | 2.661 (2.318–3.080) · faster |

Against Blood, Crowser was faster on 1 of 9 operations, slower on 8 and inconclusive on 0.

Against Chrome, Crowser was faster on 2 of 9 operations, slower on 6 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.1 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 39.919 | 0.897 |
| Parse and lay out a 1,000-row template | 28.197 | 25.936 | 1.087 |
| Update 100 of 1,000 live rows | 11.861 | 10.522 | 1.127 |
| Select and read 500 matching rows | 3.290 | 2.342 | 1.405 |
| Dispatch 1,000 bubbling events | 18.621 | 12.801 | 1.455 |
| Restyle and measure 1,000 rows | 23.120 | 10.779 | 2.145 |
| Parse and aggregate 10,000 objects | 47.128 | 11.037 | 4.270 |
| Build, filter and sort 10,000 records | 55.778 | 50.783 | 1.098 |
| Repaint and capture 300 tiles | 18.274 | 15.596 | 1.172 |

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

- crowser · Crowser/0.3.1-dev.1 · SHA-256 `09de44269681b1eac488a616ad3da6f3f7fdeadf47249bc4d02a2b240a44edba`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
