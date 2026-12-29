# Crowser 0.3.1-dev.11 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 18.498 | 9.615 | 16.896 | 0.520 (0.425–0.577) · slower | 0.913 (0.803–1.016) · unclear |
| Parse and lay out a 1,000-row template | 14.261 | 8.079 | 18.508 | 0.567 (0.498–0.678) · slower | 1.298 (1.142–1.581) · faster |
| Update 100 of 1,000 live rows | 3.388 | 3.366 | 4.978 | 0.993 (0.862–1.232) · unclear | 1.469 (1.287–1.794) · faster |
| Select and read 500 matching rows | 1.892 | 1.735 | 2.364 | 0.917 (0.766–1.103) · unclear | 1.250 (1.051–1.452) · faster |
| Dispatch 1,000 bubbling events | 9.920 | 8.632 | 7.376 | 0.870 (0.735–1.007) · unclear | 0.744 (0.674–0.840) · slower |
| Restyle and measure 1,000 rows | 4.646 | 3.778 | 11.930 | 0.813 (0.691–0.906) · slower | 2.568 (2.219–2.922) · faster |
| Parse and aggregate 10,000 objects | 13.018 | 21.273 | 5.986 | 1.634 (1.366–1.931) · faster | 0.460 (0.389–0.537) · slower |
| Build, filter and sort 10,000 records | 18.181 | 24.078 | 5.242 | 1.324 (1.276–1.484) · faster | 0.288 (0.259–0.343) · slower |
| Repaint and capture 300 tiles | 9.706 | 9.101 | 45.304 | 0.938 (0.749–1.127) · unclear | 4.668 (4.133–5.037) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.11 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 18.498 | 1.936 |
| Parse and lay out a 1,000-row template | 28.197 | 14.261 | 1.977 |
| Update 100 of 1,000 live rows | 11.861 | 3.388 | 3.501 |
| Select and read 500 matching rows | 3.290 | 1.892 | 1.739 |
| Dispatch 1,000 bubbling events | 18.621 | 9.920 | 1.877 |
| Restyle and measure 1,000 rows | 23.120 | 4.646 | 4.977 |
| Parse and aggregate 10,000 objects | 47.128 | 13.018 | 3.620 |
| Build, filter and sort 10,000 records | 55.778 | 18.181 | 3.068 |
| Repaint and capture 300 tiles | 18.274 | 9.706 | 1.883 |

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

- crowser · Crowser/0.3.1-dev.11 · SHA-256 `48b10ada29092aab31cf2cba1e5a6617ca7951dea444a1b3c1072af737779800`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
