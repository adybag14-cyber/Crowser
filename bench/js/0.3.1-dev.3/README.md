# Crowser 0.3.1-dev.3 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 23.810 | 10.201 | 16.789 | 0.428 (0.378–0.465) · slower | 0.705 (0.631–0.762) · slower |
| Parse and lay out a 1,000-row template | 17.677 | 7.691 | 16.242 | 0.435 (0.361–0.509) · slower | 0.919 (0.805–0.984) · slower |
| Update 100 of 1,000 live rows | 10.529 | 3.428 | 5.010 | 0.326 (0.286–0.414) · slower | 0.476 (0.424–0.544) · slower |
| Select and read 500 matching rows | 2.440 | 1.792 | 2.280 | 0.734 (0.610–0.976) · slower | 0.934 (0.780–1.281) · unclear |
| Dispatch 1,000 bubbling events | 13.397 | 10.469 | 7.736 | 0.781 (0.656–0.830) · slower | 0.577 (0.497–0.673) · slower |
| Restyle and measure 1,000 rows | 9.502 | 3.539 | 13.096 | 0.372 (0.315–0.487) · slower | 1.378 (1.074–1.563) · faster |
| Parse and aggregate 10,000 objects | 11.173 | 17.938 | 5.521 | 1.605 (1.344–1.814) · faster | 0.494 (0.359–0.598) · slower |
| Build, filter and sort 10,000 records | 19.949 | 24.346 | 5.569 | 1.220 (1.123–1.373) · faster | 0.279 (0.243–0.348) · slower |
| Repaint and capture 300 tiles | 8.975 | 7.898 | 47.367 | 0.880 (0.720–0.969) · slower | 5.277 (4.543–5.564) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 7 and inconclusive on 0.

Against Chrome, Crowser was faster on 2 of 9 operations, slower on 6 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.3 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 23.810 | 1.504 |
| Parse and lay out a 1,000-row template | 28.197 | 17.677 | 1.595 |
| Update 100 of 1,000 live rows | 11.861 | 10.529 | 1.127 |
| Select and read 500 matching rows | 3.290 | 2.440 | 1.348 |
| Dispatch 1,000 bubbling events | 18.621 | 13.397 | 1.390 |
| Restyle and measure 1,000 rows | 23.120 | 9.502 | 2.433 |
| Parse and aggregate 10,000 objects | 47.128 | 11.173 | 4.218 |
| Build, filter and sort 10,000 records | 55.778 | 19.949 | 2.796 |
| Repaint and capture 300 tiles | 18.274 | 8.975 | 2.036 |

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

- crowser · Crowser/0.3.1-dev.3 · SHA-256 `490abf53166d4a6574fb6d600c8b3562d10f25fc73d1cb0545bde8fdc9cdba4c`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
