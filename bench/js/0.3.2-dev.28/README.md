# Crowser 0.3.2-dev.28 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 14.344 | 7.986 | 13.762 | 0.557 (0.464–0.629) · slower | 0.959 (0.835–1.019) · unclear |
| Parse and lay out a 1,000-row template | 10.104 | 6.094 | 14.849 | 0.603 (0.527–0.787) · slower | 1.470 (1.315–1.815) · faster |
| Update 100 of 1,000 live rows | 2.913 | 2.951 | 5.230 | 1.013 (0.853–1.190) · unclear | 1.795 (1.375–2.163) · faster |
| Select and read 500 matching rows | 1.433 | 1.631 | 2.409 | 1.138 (0.982–1.257) · unclear | 1.681 (1.438–1.915) · faster |
| Dispatch 1,000 bubbling events | 8.171 | 6.450 | 6.454 | 0.789 (0.687–0.979) · slower | 0.790 (0.634–0.965) · slower |
| Restyle and measure 1,000 rows | 3.955 | 3.160 | 9.588 | 0.799 (0.649–1.077) · unclear | 2.424 (2.096–2.952) · faster |
| Parse and aggregate 10,000 objects | 9.371 | 17.060 | 4.732 | 1.821 (1.636–2.064) · faster | 0.505 (0.420–0.687) · slower |
| Build, filter and sort 10,000 records | 18.032 | 23.611 | 4.850 | 1.309 (1.200–1.429) · faster | 0.269 (0.230–0.342) · slower |
| Repaint and capture 300 tiles | 7.616 | 7.719 | 43.026 | 1.013 (0.842–1.112) · unclear | 5.649 (4.908–6.347) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.28 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 14.344 | 2.497 |
| Parse and lay out a 1,000-row template | 28.197 | 10.104 | 2.791 |
| Update 100 of 1,000 live rows | 11.861 | 2.913 | 4.072 |
| Select and read 500 matching rows | 3.290 | 1.433 | 2.296 |
| Dispatch 1,000 bubbling events | 18.621 | 8.171 | 2.279 |
| Restyle and measure 1,000 rows | 23.120 | 3.955 | 5.845 |
| Parse and aggregate 10,000 objects | 47.128 | 9.371 | 5.029 |
| Build, filter and sort 10,000 records | 55.778 | 18.032 | 3.093 |
| Repaint and capture 300 tiles | 18.274 | 7.616 | 2.399 |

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

- crowser · Crowser/0.3.2-dev.28 · SHA-256 `39a6d8b81dd6dc7c4e331c76074506c23439738801b864c4c0c7228c540a39ea`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
