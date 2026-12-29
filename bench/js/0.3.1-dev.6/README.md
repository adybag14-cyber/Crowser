# Crowser 0.3.1-dev.6 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 24.837 | 10.476 | 17.415 | 0.422 (0.385–0.461) · slower | 0.701 (0.679–0.775) · slower |
| Parse and lay out a 1,000-row template | 18.385 | 9.185 | 17.847 | 0.500 (0.433–0.528) · slower | 0.971 (0.875–1.072) · unclear |
| Update 100 of 1,000 live rows | 4.975 | 4.053 | 5.737 | 0.815 (0.660–0.990) · slower | 1.153 (0.916–1.316) · unclear |
| Select and read 500 matching rows | 2.244 | 2.128 | 2.525 | 0.948 (0.803–1.098) · unclear | 1.125 (1.019–1.309) · faster |
| Dispatch 1,000 bubbling events | 10.335 | 8.144 | 6.962 | 0.788 (0.697–0.868) · slower | 0.674 (0.598–0.740) · slower |
| Restyle and measure 1,000 rows | 5.173 | 3.911 | 12.393 | 0.756 (0.661–0.871) · slower | 2.396 (2.142–2.647) · faster |
| Parse and aggregate 10,000 objects | 14.159 | 22.114 | 5.849 | 1.562 (1.272–1.945) · faster | 0.413 (0.332–0.538) · slower |
| Build, filter and sort 10,000 records | 23.518 | 33.653 | 6.073 | 1.431 (1.274–1.555) · faster | 0.258 (0.214–0.310) · slower |
| Repaint and capture 300 tiles | 10.671 | 10.338 | 43.351 | 0.969 (0.881–1.040) · unclear | 4.063 (3.787–4.615) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 5 and inconclusive on 2.

Against Chrome, Crowser was faster on 3 of 9 operations, slower on 4 and inconclusive on 2.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.6 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 24.837 | 1.442 |
| Parse and lay out a 1,000-row template | 28.197 | 18.385 | 1.534 |
| Update 100 of 1,000 live rows | 11.861 | 4.975 | 2.384 |
| Select and read 500 matching rows | 3.290 | 2.244 | 1.466 |
| Dispatch 1,000 bubbling events | 18.621 | 10.335 | 1.802 |
| Restyle and measure 1,000 rows | 23.120 | 5.173 | 4.470 |
| Parse and aggregate 10,000 objects | 47.128 | 14.159 | 3.329 |
| Build, filter and sort 10,000 records | 55.778 | 23.518 | 2.372 |
| Repaint and capture 300 tiles | 18.274 | 10.671 | 1.713 |

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 92/92 | None |
| [Blood](../0.3.0/blood-apps.json) | 91/92 | scene |
| [Chrome](../0.3.0/chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 8,993 of 9,015 executed variants, with 394 skipped. Against 0.3.0, 458 variants gained a pass and 0 lost one. The [script-mode results](test262.json.gz) cover only these selected directories.

## Executable identities

- crowser · Crowser/0.3.1-dev.6 · SHA-256 `dfa3b20ba6c7e05439654dff9ababf052c58c2adc9cdaa923c9090a3b2913b7b`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
