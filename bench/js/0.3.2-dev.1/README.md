# Crowser 0.3.2-dev.1 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 15.125 | 9.589 | 15.303 | 0.634 (0.515–0.712) · slower | 1.012 (0.868–1.146) · unclear |
| Parse and lay out a 1,000-row template | 10.248 | 5.803 | 14.753 | 0.566 (0.508–0.674) · slower | 1.440 (1.311–1.746) · faster |
| Update 100 of 1,000 live rows | 2.700 | 2.870 | 5.046 | 1.063 (0.880–1.310) · unclear | 1.869 (1.539–2.202) · faster |
| Select and read 500 matching rows | 1.796 | 2.224 | 2.921 | 1.238 (1.020–1.364) · faster | 1.626 (1.306–1.904) · faster |
| Dispatch 1,000 bubbling events | 9.769 | 8.388 | 7.191 | 0.859 (0.721–1.010) · unclear | 0.736 (0.623–0.914) · slower |
| Restyle and measure 1,000 rows | 3.498 | 3.311 | 10.054 | 0.947 (0.726–1.076) · unclear | 2.874 (2.214–3.222) · faster |
| Parse and aggregate 10,000 objects | 12.220 | 15.706 | 4.257 | 1.285 (1.180–1.422) · faster | 0.348 (0.304–0.404) · slower |
| Build, filter and sort 10,000 records | 24.049 | 30.535 | 5.670 | 1.270 (1.173–1.460) · faster | 0.236 (0.206–0.271) · slower |
| Repaint and capture 300 tiles | 8.112 | 9.138 | 41.254 | 1.126 (0.956–1.250) · unclear | 5.086 (4.575–5.513) · faster |

Against Blood, Crowser was faster on 3 of 9 operations, slower on 2 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.1 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 15.125 | 2.368 |
| Parse and lay out a 1,000-row template | 28.197 | 10.248 | 2.752 |
| Update 100 of 1,000 live rows | 11.861 | 2.700 | 4.394 |
| Select and read 500 matching rows | 3.290 | 1.796 | 1.832 |
| Dispatch 1,000 bubbling events | 18.621 | 9.769 | 1.906 |
| Restyle and measure 1,000 rows | 23.120 | 3.498 | 6.609 |
| Parse and aggregate 10,000 objects | 47.128 | 12.220 | 3.856 |
| Build, filter and sort 10,000 records | 55.778 | 24.049 | 2.319 |
| Repaint and capture 300 tiles | 18.274 | 8.112 | 2.253 |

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

- crowser · Crowser/0.3.2-dev.1 · SHA-256 `90026d777d8916be8d2f2f9e8cf7194ecdcc090b543f3c2d3c670212456e5f82`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
