# Crowser 0.3.1-dev.10 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.718 | 8.090 | 13.851 | 0.457 (0.404–0.547) · slower | 0.782 (0.701–0.890) · slower |
| Parse and lay out a 1,000-row template | 14.731 | 7.042 | 15.455 | 0.478 (0.360–0.526) · slower | 1.049 (0.966–1.132) · unclear |
| Update 100 of 1,000 live rows | 2.748 | 3.186 | 4.665 | 1.159 (0.859–1.507) · unclear | 1.698 (1.285–1.976) · faster |
| Select and read 500 matching rows | 2.059 | 2.001 | 2.959 | 0.972 (0.799–1.202) · unclear | 1.437 (1.275–1.775) · faster |
| Dispatch 1,000 bubbling events | 8.636 | 7.867 | 5.954 | 0.911 (0.802–1.063) · unclear | 0.689 (0.606–0.810) · slower |
| Restyle and measure 1,000 rows | 4.832 | 3.893 | 11.710 | 0.805 (0.640–1.069) · unclear | 2.423 (2.150–3.178) · faster |
| Parse and aggregate 10,000 objects | 12.712 | 16.948 | 4.681 | 1.333 (1.203–1.592) · faster | 0.368 (0.340–0.463) · slower |
| Build, filter and sort 10,000 records | 20.334 | 28.523 | 6.164 | 1.403 (1.297–1.524) · faster | 0.303 (0.272–0.358) · slower |
| Repaint and capture 300 tiles | 8.364 | 8.929 | 42.434 | 1.068 (0.871–1.226) · unclear | 5.073 (4.435–5.796) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 2 and inconclusive on 5.

Against Chrome, Crowser was faster on 4 of 9 operations, slower on 4 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.10 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 17.718 | 2.021 |
| Parse and lay out a 1,000-row template | 28.197 | 14.731 | 1.914 |
| Update 100 of 1,000 live rows | 11.861 | 2.748 | 4.316 |
| Select and read 500 matching rows | 3.290 | 2.059 | 1.598 |
| Dispatch 1,000 bubbling events | 18.621 | 8.636 | 2.156 |
| Restyle and measure 1,000 rows | 23.120 | 4.832 | 4.784 |
| Parse and aggregate 10,000 objects | 47.128 | 12.712 | 3.707 |
| Build, filter and sort 10,000 records | 55.778 | 20.334 | 2.743 |
| Repaint and capture 300 tiles | 18.274 | 8.364 | 2.185 |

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

- crowser · Crowser/0.3.1-dev.10 · SHA-256 `de75b47612610ea761dc77a6324a7f9a38400d10e531e6475dffa4f86011ea2e`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
