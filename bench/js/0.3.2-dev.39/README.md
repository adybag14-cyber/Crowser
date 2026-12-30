# Crowser 0.3.2-dev.39 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 14.724 | 6.821 | 13.809 | 0.463 (0.426–0.534) · slower | 0.938 (0.827–1.064) · unclear |
| Parse and lay out a 1,000-row template | 11.152 | 6.393 | 15.008 | 0.573 (0.503–0.698) · slower | 1.346 (1.198–1.574) · faster |
| Update 100 of 1,000 live rows | 2.746 | 3.502 | 4.678 | 1.275 (1.040–1.497) · faster | 1.704 (1.460–2.081) · faster |
| Select and read 500 matching rows | 1.527 | 2.047 | 2.331 | 1.341 (1.085–1.662) · faster | 1.527 (1.258–1.793) · faster |
| Dispatch 1,000 bubbling events | 7.749 | 8.001 | 5.723 | 1.033 (0.853–1.112) · unclear | 0.739 (0.654–0.849) · slower |
| Restyle and measure 1,000 rows | 4.045 | 3.300 | 9.980 | 0.816 (0.627–1.133) · unclear | 2.467 (2.099–3.192) · faster |
| Parse and aggregate 10,000 objects | 12.120 | 21.397 | 6.077 | 1.765 (1.627–1.969) · faster | 0.501 (0.458–0.549) · slower |
| Build, filter and sort 10,000 records | 18.823 | 26.188 | 5.432 | 1.391 (1.262–1.536) · faster | 0.289 (0.245–0.329) · slower |
| Repaint and capture 300 tiles | 8.437 | 8.581 | 41.839 | 1.017 (0.855–1.159) · unclear | 4.959 (4.379–5.579) · faster |

Against Blood, Crowser was faster on 4 of 9 operations, slower on 2 and inconclusive on 3.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.39 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 14.724 | 2.432 |
| Parse and lay out a 1,000-row template | 28.197 | 11.152 | 2.528 |
| Update 100 of 1,000 live rows | 11.861 | 2.746 | 4.320 |
| Select and read 500 matching rows | 3.290 | 1.527 | 2.155 |
| Dispatch 1,000 bubbling events | 18.621 | 7.749 | 2.403 |
| Restyle and measure 1,000 rows | 23.120 | 4.045 | 5.716 |
| Parse and aggregate 10,000 objects | 47.128 | 12.120 | 3.888 |
| Build, filter and sort 10,000 records | 55.778 | 18.823 | 2.963 |
| Repaint and capture 300 tiles | 18.274 | 8.437 | 2.166 |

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

- crowser · Crowser/0.3.2-dev.39 · SHA-256 `d77d2905cc39c20a7e0ffcf616dfe538d4288047dee6f934b9175055e8859a08`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
