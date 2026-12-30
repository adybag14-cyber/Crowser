# Crowser 0.3.2 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.770 | 7.779 | 14.354 | 0.438 (0.361–0.508) · slower | 0.808 (0.760–0.916) · slower |
| Parse and lay out a 1,000-row template | 13.245 | 6.269 | 14.197 | 0.473 (0.417–0.553) · slower | 1.072 (1.001–1.349) · faster |
| Update 100 of 1,000 live rows | 2.999 | 2.840 | 5.555 | 0.947 (0.789–1.203) · unclear | 1.852 (1.513–2.291) · faster |
| Select and read 500 matching rows | 1.791 | 1.860 | 2.731 | 1.039 (0.872–1.323) · unclear | 1.525 (1.305–1.890) · faster |
| Dispatch 1,000 bubbling events | 9.789 | 7.240 | 6.796 | 0.740 (0.693–0.824) · slower | 0.694 (0.653–0.762) · slower |
| Restyle and measure 1,000 rows | 4.364 | 3.536 | 9.847 | 0.810 (0.652–1.017) · unclear | 2.256 (1.959–2.729) · faster |
| Parse and aggregate 10,000 objects | 8.089 | 15.811 | 5.385 | 1.955 (1.739–2.218) · faster | 0.666 (0.492–0.836) · slower |
| Build, filter and sort 10,000 records | 18.299 | 26.184 | 5.358 | 1.431 (1.264–1.582) · faster | 0.293 (0.232–0.380) · slower |
| Repaint and capture 300 tiles | 8.260 | 8.749 | 46.268 | 1.059 (0.903–1.227) · unclear | 5.601 (4.822–6.537) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 4 and inconclusive on 0.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 17.770 | 2.015 |
| Parse and lay out a 1,000-row template | 28.197 | 13.245 | 2.129 |
| Update 100 of 1,000 live rows | 11.861 | 2.999 | 3.955 |
| Select and read 500 matching rows | 3.290 | 1.791 | 1.837 |
| Dispatch 1,000 bubbling events | 18.621 | 9.789 | 1.902 |
| Restyle and measure 1,000 rows | 23.120 | 4.364 | 5.298 |
| Parse and aggregate 10,000 objects | 47.128 | 8.089 | 5.826 |
| Build, filter and sort 10,000 records | 55.778 | 18.299 | 3.048 |
| Repaint and capture 300 tiles | 18.274 | 8.260 | 2.212 |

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

- crowser · Crowser/0.3.2 · SHA-256 `56f0380ec7cdcdaf126771526f34a9178045e62fe46cd01b175f7bf6a9dd15b9`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
