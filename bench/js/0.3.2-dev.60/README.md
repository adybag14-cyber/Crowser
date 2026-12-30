# Crowser 0.3.2-dev.60 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 15.656 | 7.721 | 13.887 | 0.493 (0.413–0.571) · slower | 0.887 (0.811–0.946) · slower |
| Parse and lay out a 1,000-row template | 14.362 | 7.856 | 17.310 | 0.547 (0.488–0.649) · slower | 1.205 (1.078–1.328) · faster |
| Update 100 of 1,000 live rows | 2.919 | 2.587 | 4.537 | 0.886 (0.736–1.012) · unclear | 1.554 (1.274–1.814) · faster |
| Select and read 500 matching rows | 1.371 | 1.374 | 2.100 | 1.002 (0.810–1.186) · unclear | 1.531 (1.210–1.750) · faster |
| Dispatch 1,000 bubbling events | 8.234 | 8.000 | 4.856 | 0.972 (0.808–1.165) · unclear | 0.590 (0.521–0.761) · slower |
| Restyle and measure 1,000 rows | 4.351 | 3.284 | 10.913 | 0.755 (0.578–0.889) · slower | 2.508 (1.884–2.890) · faster |
| Parse and aggregate 10,000 objects | 10.428 | 18.763 | 5.534 | 1.799 (1.602–1.953) · faster | 0.531 (0.431–0.625) · slower |
| Build, filter and sort 10,000 records | 20.209 | 26.823 | 5.662 | 1.327 (1.168–1.473) · faster | 0.280 (0.228–0.329) · slower |
| Repaint and capture 300 tiles | 8.040 | 7.608 | 45.538 | 0.946 (0.776–1.208) · unclear | 5.664 (5.269–6.370) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 4 and inconclusive on 0.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.60 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 15.656 | 2.287 |
| Parse and lay out a 1,000-row template | 28.197 | 14.362 | 1.963 |
| Update 100 of 1,000 live rows | 11.861 | 2.919 | 4.064 |
| Select and read 500 matching rows | 3.290 | 1.371 | 2.399 |
| Dispatch 1,000 bubbling events | 18.621 | 8.234 | 2.261 |
| Restyle and measure 1,000 rows | 23.120 | 4.351 | 5.314 |
| Parse and aggregate 10,000 objects | 47.128 | 10.428 | 4.519 |
| Build, filter and sort 10,000 records | 55.778 | 20.209 | 2.760 |
| Repaint and capture 300 tiles | 18.274 | 8.040 | 2.273 |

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

- crowser · Crowser/0.3.2-dev.60 · SHA-256 `9d1d80b4a9741651a7221dc99fbf56a9eaad4cddc92d66b2e881b2ef2cb2e753`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
