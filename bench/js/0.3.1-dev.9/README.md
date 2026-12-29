# Crowser 0.3.1-dev.9 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 21.582 | 9.318 | 16.613 | 0.432 (0.367–0.481) · slower | 0.770 (0.661–0.856) · slower |
| Parse and lay out a 1,000-row template | 15.366 | 6.953 | 15.220 | 0.452 (0.407–0.523) · slower | 0.991 (0.905–1.147) · unclear |
| Update 100 of 1,000 live rows | 5.014 | 3.999 | 6.194 | 0.798 (0.663–0.959) · slower | 1.235 (1.081–1.419) · faster |
| Select and read 500 matching rows | 1.881 | 1.963 | 2.888 | 1.044 (0.902–1.281) · unclear | 1.535 (1.288–1.641) · faster |
| Dispatch 1,000 bubbling events | 7.121 | 5.610 | 5.747 | 0.788 (0.647–1.019) · unclear | 0.807 (0.628–1.041) · unclear |
| Restyle and measure 1,000 rows | 3.962 | 3.622 | 10.242 | 0.914 (0.643–1.073) · unclear | 2.585 (1.878–2.831) · faster |
| Parse and aggregate 10,000 objects | 11.699 | 16.170 | 4.777 | 1.382 (1.187–1.543) · faster | 0.408 (0.330–0.473) · slower |
| Build, filter and sort 10,000 records | 40.303 | 30.590 | 5.814 | 0.759 (0.632–0.846) · slower | 0.144 (0.124–0.167) · slower |
| Repaint and capture 300 tiles | 8.855 | 9.312 | 47.122 | 1.052 (0.889–1.192) · unclear | 5.321 (4.594–5.638) · faster |

Against Blood, Crowser was faster on 1 of 9 operations, slower on 4 and inconclusive on 4.

Against Chrome, Crowser was faster on 4 of 9 operations, slower on 3 and inconclusive on 2.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.9 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 21.582 | 1.659 |
| Parse and lay out a 1,000-row template | 28.197 | 15.366 | 1.835 |
| Update 100 of 1,000 live rows | 11.861 | 5.014 | 2.365 |
| Select and read 500 matching rows | 3.290 | 1.881 | 1.749 |
| Dispatch 1,000 bubbling events | 18.621 | 7.121 | 2.615 |
| Restyle and measure 1,000 rows | 23.120 | 3.962 | 5.835 |
| Parse and aggregate 10,000 objects | 47.128 | 11.699 | 4.028 |
| Build, filter and sort 10,000 records | 55.778 | 40.303 | 1.384 |
| Repaint and capture 300 tiles | 18.274 | 8.855 | 2.064 |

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

- crowser · Crowser/0.3.1-dev.9 · SHA-256 `b52e9598498a7f2c8cc8f82df44933abca17052b0d4552212c6d59c0a5e4ad0c`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
