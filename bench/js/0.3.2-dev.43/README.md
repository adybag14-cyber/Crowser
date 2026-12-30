# Crowser 0.3.2-dev.43 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 14.931 | 8.079 | 15.671 | 0.541 (0.477–0.615) · slower | 1.050 (0.939–1.115) · unclear |
| Parse and lay out a 1,000-row template | 10.366 | 6.982 | 14.247 | 0.674 (0.588–0.764) · slower | 1.374 (1.217–1.567) · faster |
| Update 100 of 1,000 live rows | 3.636 | 3.411 | 5.615 | 0.938 (0.847–1.113) · unclear | 1.544 (1.363–1.791) · faster |
| Select and read 500 matching rows | 1.566 | 1.747 | 2.549 | 1.116 (0.826–1.305) · unclear | 1.628 (1.218–2.050) · faster |
| Dispatch 1,000 bubbling events | 8.096 | 6.857 | 5.622 | 0.847 (0.636–1.064) · unclear | 0.694 (0.498–0.873) · slower |
| Restyle and measure 1,000 rows | 3.723 | 3.681 | 10.852 | 0.989 (0.755–1.250) · unclear | 2.915 (2.279–3.613) · faster |
| Parse and aggregate 10,000 objects | 12.084 | 22.615 | 5.913 | 1.871 (1.711–1.990) · faster | 0.489 (0.442–0.558) · slower |
| Build, filter and sort 10,000 records | 23.005 | 28.902 | 5.131 | 1.256 (1.108–1.378) · faster | 0.223 (0.199–0.273) · slower |
| Repaint and capture 300 tiles | 10.259 | 10.127 | 43.199 | 0.987 (0.889–1.142) · unclear | 4.211 (3.764–4.933) · faster |

Against Blood, Crowser was faster on 2 of 9 operations, slower on 2 and inconclusive on 5.

Against Chrome, Crowser was faster on 5 of 9 operations, slower on 3 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.2-dev.43 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 14.931 | 2.398 |
| Parse and lay out a 1,000-row template | 28.197 | 10.366 | 2.720 |
| Update 100 of 1,000 live rows | 11.861 | 3.636 | 3.262 |
| Select and read 500 matching rows | 3.290 | 1.566 | 2.101 |
| Dispatch 1,000 bubbling events | 18.621 | 8.096 | 2.300 |
| Restyle and measure 1,000 rows | 23.120 | 3.723 | 6.209 |
| Parse and aggregate 10,000 objects | 47.128 | 12.084 | 3.900 |
| Build, filter and sort 10,000 records | 55.778 | 23.005 | 2.425 |
| Repaint and capture 300 tiles | 18.274 | 10.259 | 1.781 |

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

- crowser · Crowser/0.3.2-dev.43 · SHA-256 `d5255c537021ebd24d273aa6922801a933bf38dbb28b2fcba58ad7b72c4b0014`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
