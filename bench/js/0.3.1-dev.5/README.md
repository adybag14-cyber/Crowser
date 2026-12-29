# Crowser 0.3.1-dev.5 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 24.392 | 10.003 | 16.177 | 0.410 (0.360–0.457) · slower | 0.663 (0.600–0.711) · slower |
| Parse and lay out a 1,000-row template | 18.129 | 7.716 | 17.360 | 0.426 (0.368–0.453) · slower | 0.958 (0.782–1.048) · unclear |
| Update 100 of 1,000 live rows | 3.747 | 2.801 | 5.224 | 0.747 (0.576–0.908) · slower | 1.394 (1.025–1.748) · faster |
| Select and read 500 matching rows | 1.652 | 1.631 | 2.184 | 0.988 (0.852–1.214) · unclear | 1.322 (1.138–1.527) · faster |
| Dispatch 1,000 bubbling events | 8.304 | 5.607 | 4.868 | 0.675 (0.583–0.841) · slower | 0.586 (0.509–0.765) · slower |
| Restyle and measure 1,000 rows | 4.019 | 3.030 | 10.086 | 0.754 (0.598–0.925) · slower | 2.510 (2.102–2.717) · faster |
| Parse and aggregate 10,000 objects | 11.407 | 16.196 | 5.269 | 1.420 (1.314–1.592) · faster | 0.462 (0.389–0.508) · slower |
| Build, filter and sort 10,000 records | 18.115 | 22.847 | 5.411 | 1.261 (1.157–1.463) · faster | 0.299 (0.240–0.357) · slower |
| Repaint and capture 300 tiles | 7.802 | 8.529 | 39.690 | 1.093 (0.830–1.241) · unclear | 5.087 (4.459–6.025) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 5 and inconclusive on 2.

Against Chrome, Crowser was faster on 4 of 9 operations, slower on 4 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.5 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 24.392 | 1.468 |
| Parse and lay out a 1,000-row template | 28.197 | 18.129 | 1.555 |
| Update 100 of 1,000 live rows | 11.861 | 3.747 | 3.166 |
| Select and read 500 matching rows | 3.290 | 1.652 | 1.992 |
| Dispatch 1,000 bubbling events | 18.621 | 8.304 | 2.242 |
| Restyle and measure 1,000 rows | 23.120 | 4.019 | 5.753 |
| Parse and aggregate 10,000 objects | 47.128 | 11.407 | 4.132 |
| Build, filter and sort 10,000 records | 55.778 | 18.115 | 3.079 |
| Repaint and capture 300 tiles | 18.274 | 7.802 | 2.342 |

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

- crowser · Crowser/0.3.1-dev.5 · SHA-256 `a6dd5a0ad3535e926ae07f4050c26d4d9e826a1343d36c97e2a073eb9c5c5f5d`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
