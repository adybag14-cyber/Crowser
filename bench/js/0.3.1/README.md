# Crowser 0.3.1 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 19.029 | 10.942 | 19.559 | 0.575 (0.538–0.636) · slower | 1.028 (0.907–1.188) · unclear |
| Parse and lay out a 1,000-row template | 12.972 | 7.951 | 17.849 | 0.613 (0.548–0.678) · slower | 1.376 (1.252–1.507) · faster |
| Update 100 of 1,000 live rows | 3.277 | 2.934 | 4.700 | 0.895 (0.712–1.162) · unclear | 1.434 (1.297–1.739) · faster |
| Select and read 500 matching rows | 1.444 | 1.472 | 2.409 | 1.020 (0.862–1.212) · unclear | 1.668 (1.427–2.032) · faster |
| Dispatch 1,000 bubbling events | 8.062 | 7.136 | 5.508 | 0.885 (0.712–1.115) · unclear | 0.683 (0.593–0.859) · slower |
| Restyle and measure 1,000 rows | 4.492 | 3.674 | 11.733 | 0.818 (0.670–0.988) · slower | 2.612 (2.079–3.028) · faster |
| Parse and aggregate 10,000 objects | 11.807 | 18.443 | 6.184 | 1.562 (1.303–1.756) · faster | 0.524 (0.415–0.602) · slower |
| Build, filter and sort 10,000 records | 17.576 | 26.005 | 5.375 | 1.480 (1.239–1.653) · faster | 0.306 (0.246–0.364) · slower |
| Repaint and capture 300 tiles | 8.529 | 8.624 | 44.075 | 1.011 (0.806–1.111) · unclear | 5.167 (4.433–5.670) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 19.029 | 1.882 |
| Parse and lay out a 1,000-row template | 28.197 | 12.972 | 2.174 |
| Update 100 of 1,000 live rows | 11.861 | 3.277 | 3.619 |
| Select and read 500 matching rows | 3.290 | 1.444 | 2.279 |
| Dispatch 1,000 bubbling events | 18.621 | 8.062 | 2.310 |
| Restyle and measure 1,000 rows | 23.120 | 4.492 | 5.147 |
| Parse and aggregate 10,000 objects | 47.128 | 11.807 | 3.992 |
| Build, filter and sort 10,000 records | 55.778 | 17.576 | 3.173 |
| Repaint and capture 300 tiles | 18.274 | 8.529 | 2.142 |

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

- crowser · Crowser/0.3.1 · SHA-256 `a1c33f4d3d4f0113a2539f50f1854dc3b7cac4257303510f6ed6044db494b571`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
