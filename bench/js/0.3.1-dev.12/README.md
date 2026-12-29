# Crowser 0.3.1-dev.12 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 20.527 | 10.354 | 17.148 | 0.504 (0.460–0.551) · slower | 0.835 (0.773–0.894) · slower |
| Parse and lay out a 1,000-row template | 15.389 | 8.804 | 18.060 | 0.572 (0.530–0.621) · slower | 1.174 (1.076–1.239) · faster |
| Update 100 of 1,000 live rows | 3.986 | 3.757 | 5.616 | 0.943 (0.831–1.189) · unclear | 1.409 (1.215–1.738) · faster |
| Select and read 500 matching rows | 1.909 | 1.792 | 2.450 | 0.939 (0.838–1.081) · unclear | 1.283 (1.118–1.446) · faster |
| Dispatch 1,000 bubbling events | 9.979 | 8.295 | 6.628 | 0.831 (0.706–0.973) · slower | 0.664 (0.572–0.744) · slower |
| Restyle and measure 1,000 rows | 5.014 | 4.199 | 12.750 | 0.837 (0.719–0.980) · slower | 2.543 (2.161–2.651) · faster |
| Parse and aggregate 10,000 objects | 16.863 | 22.720 | 6.259 | 1.347 (1.199–1.611) · faster | 0.371 (0.321–0.434) · slower |
| Build, filter and sort 10,000 records | 25.376 | 35.253 | 6.251 | 1.389 (1.275–1.656) · faster | 0.246 (0.218–0.302) · slower |
| Repaint and capture 300 tiles | 9.536 | 10.372 | 44.429 | 1.088 (0.847–1.269) · unclear | 4.659 (3.836–5.037) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 4 and inconclusive on 3.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 4 and inconclusive on 0.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.12 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 20.527 | 1.745 |
| Parse and lay out a 1,000-row template | 28.197 | 15.389 | 1.832 |
| Update 100 of 1,000 live rows | 11.861 | 3.986 | 2.976 |
| Select and read 500 matching rows | 3.290 | 1.909 | 1.724 |
| Dispatch 1,000 bubbling events | 18.621 | 9.979 | 1.866 |
| Restyle and measure 1,000 rows | 23.120 | 5.014 | 4.611 |
| Parse and aggregate 10,000 objects | 47.128 | 16.863 | 2.795 |
| Build, filter and sort 10,000 records | 55.778 | 25.376 | 2.198 |
| Repaint and capture 300 tiles | 18.274 | 9.536 | 1.916 |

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

- crowser · Crowser/0.3.1-dev.12 · SHA-256 `7b490927d50ff411f26cb7b473febcf54fc9be97584f949c03779955add17fab`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
