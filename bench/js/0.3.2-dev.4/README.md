# Crowser 0.3.2-dev.4 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 17.696 | 9.711 | 16.611 | 0.549 (0.507–0.643) · slower | 0.939 (0.879–1.119) · unclear |
| Parse and lay out a 1,000-row template | 11.766 | 7.138 | 17.505 | 0.607 (0.556–0.707) · slower | 1.488 (1.334–1.684) · faster |
| Update 100 of 1,000 live rows | 2.526 | 3.010 | 4.868 | 1.192 (1.019–1.420) · faster | 1.927 (1.669–2.366) · faster |
| Select and read 500 matching rows | 1.511 | 1.683 | 2.658 | 1.113 (0.955–1.242) · unclear | 1.759 (1.583–1.912) · faster |
| Dispatch 1,000 bubbling events | 6.749 | 7.418 | 4.493 | 1.099 (0.719–1.231) · unclear | 0.666 (0.540–0.853) · slower |
| Restyle and measure 1,000 rows | 3.747 | 3.715 | 10.597 | 0.991 (0.693–1.287) · unclear | 2.828 (2.159–3.449) · faster |
| Parse and aggregate 10,000 objects | 14.345 | 21.622 | 5.215 | 1.507 (1.337–1.729) · faster | 0.364 (0.330–0.431) · slower |
| Build, filter and sort 10,000 records | 19.924 | 24.948 | 5.285 | 1.252 (1.108–1.424) · faster | 0.265 (0.230–0.327) · slower |
| Repaint and capture 300 tiles | 7.356 | 7.488 | 41.366 | 1.018 (0.835–1.238) · unclear | 5.624 (4.586–6.509) · faster |

Against Blood, Crowser was faster on 3 of 9 operations, slower on 2 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.4 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 17.696 | 2.024 |
| Parse and lay out a 1,000-row template | 28.197 | 11.766 | 2.396 |
| Update 100 of 1,000 live rows | 11.861 | 2.526 | 4.695 |
| Select and read 500 matching rows | 3.290 | 1.511 | 2.177 |
| Dispatch 1,000 bubbling events | 18.621 | 6.749 | 2.759 |
| Restyle and measure 1,000 rows | 23.120 | 3.747 | 6.170 |
| Parse and aggregate 10,000 objects | 47.128 | 14.345 | 3.285 |
| Build, filter and sort 10,000 records | 55.778 | 19.924 | 2.800 |
| Repaint and capture 300 tiles | 18.274 | 7.356 | 2.484 |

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

- crowser · Crowser/0.3.2-dev.4 · SHA-256 `25cbebf93f3ffcf7b4bfcb814cae05245d654bc1b09f267b63d1db3e6e28b241`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
