# Crowser 0.3.1-dev.16 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 16.633 | 10.938 | 17.836 | 0.658 (0.571–0.682) · slower | 1.072 (0.967–1.162) · unclear |
| Parse and lay out a 1,000-row template | 13.293 | 8.267 | 17.847 | 0.622 (0.555–0.755) · slower | 1.343 (1.242–1.561) · faster |
| Update 100 of 1,000 live rows | 3.563 | 3.712 | 5.189 | 1.042 (0.929–1.217) · unclear | 1.456 (1.298–1.613) · faster |
| Select and read 500 matching rows | 1.889 | 1.992 | 2.841 | 1.054 (0.902–1.211) · unclear | 1.504 (1.291–1.799) · faster |
| Dispatch 1,000 bubbling events | 10.400 | 9.353 | 7.150 | 0.899 (0.796–1.099) · unclear | 0.687 (0.610–0.867) · slower |
| Restyle and measure 1,000 rows | 5.063 | 4.204 | 11.753 | 0.830 (0.634–1.083) · unclear | 2.321 (2.145–2.948) · faster |
| Parse and aggregate 10,000 objects | 14.526 | 22.348 | 5.731 | 1.538 (1.323–1.735) · faster | 0.395 (0.321–0.457) · slower |
| Build, filter and sort 10,000 records | 19.262 | 24.994 | 5.246 | 1.298 (1.143–1.536) · faster | 0.272 (0.243–0.323) · slower |
| Repaint and capture 300 tiles | 9.291 | 10.459 | 44.261 | 1.126 (0.982–1.219) · unclear | 4.764 (4.166–5.381) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 2 and inconclusive on 5.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.16 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 16.633 | 2.153 |
| Parse and lay out a 1,000-row template | 28.197 | 13.293 | 2.121 |
| Update 100 of 1,000 live rows | 11.861 | 3.563 | 3.329 |
| Select and read 500 matching rows | 3.290 | 1.889 | 1.742 |
| Dispatch 1,000 bubbling events | 18.621 | 10.400 | 1.790 |
| Restyle and measure 1,000 rows | 23.120 | 5.063 | 4.566 |
| Parse and aggregate 10,000 objects | 47.128 | 14.526 | 3.244 |
| Build, filter and sort 10,000 records | 55.778 | 19.262 | 2.896 |
| Repaint and capture 300 tiles | 18.274 | 9.291 | 1.967 |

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

- crowser · Crowser/0.3.1-dev.16 · SHA-256 `640505722e263a6f43dcd58391b9c245a9af5b4e7e012cdd652dc8adc50b48bc`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
