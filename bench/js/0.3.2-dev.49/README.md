# Crowser 0.3.2-dev.49 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 15.679 | 7.133 | 14.018 | 0.455 (0.360–0.571) · slower | 0.894 (0.813–0.956) · slower |
| Parse and lay out a 1,000-row template | 13.159 | 7.751 | 16.381 | 0.589 (0.521–0.661) · slower | 1.245 (1.120–1.405) · faster |
| Update 100 of 1,000 live rows | 3.340 | 3.544 | 5.107 | 1.061 (0.846–1.307) · unclear | 1.529 (1.327–1.942) · faster |
| Select and read 500 matching rows | 1.506 | 1.629 | 2.724 | 1.082 (0.976–1.332) · unclear | 1.809 (1.498–2.150) · faster |
| Dispatch 1,000 bubbling events | 7.147 | 6.360 | 5.817 | 0.890 (0.708–1.081) · unclear | 0.814 (0.594–1.047) · unclear |
| Restyle and measure 1,000 rows | 4.670 | 3.426 | 10.061 | 0.734 (0.514–0.947) · slower | 2.154 (1.642–2.592) · faster |
| Parse and aggregate 10,000 objects | 10.884 | 15.834 | 5.177 | 1.455 (1.249–1.652) · faster | 0.476 (0.370–0.563) · slower |
| Build, filter and sort 10,000 records | 16.753 | 21.699 | 5.267 | 1.295 (1.217–1.406) · faster | 0.314 (0.254–0.377) · slower |
| Repaint and capture 300 tiles | 8.141 | 7.183 | 40.691 | 0.882 (0.712–1.156) · unclear | 4.998 (4.310–5.815) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 3 and inconclusive on 4.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.49 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 15.679 | 2.284 |
| Parse and lay out a 1,000-row template | 28.197 | 13.159 | 2.143 |
| Update 100 of 1,000 live rows | 11.861 | 3.340 | 3.551 |
| Select and read 500 matching rows | 3.290 | 1.506 | 2.185 |
| Dispatch 1,000 bubbling events | 18.621 | 7.147 | 2.605 |
| Restyle and measure 1,000 rows | 23.120 | 4.670 | 4.951 |
| Parse and aggregate 10,000 objects | 47.128 | 10.884 | 4.330 |
| Build, filter and sort 10,000 records | 55.778 | 16.753 | 3.329 |
| Repaint and capture 300 tiles | 18.274 | 8.141 | 2.245 |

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

- crowser · Crowser/0.3.2-dev.49 · SHA-256 `0e921344493c3eeeadb9145478067792d836f015ab9cc291a9b459f1340226bd`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
