# Crowser 0.3.1-dev.2 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 29.337 | 10.451 | 20.213 | 0.356 (0.320–0.445) · slower | 0.689 (0.609–0.761) · slower |
| Parse and lay out a 1,000-row template | 16.915 | 7.191 | 15.115 | 0.425 (0.332–0.472) · slower | 0.894 (0.766–1.036) · unclear |
| Update 100 of 1,000 live rows | 11.238 | 3.043 | 5.107 | 0.271 (0.218–0.345) · slower | 0.454 (0.403–0.591) · slower |
| Select and read 500 matching rows | 1.922 | 1.413 | 2.388 | 0.735 (0.627–0.898) · slower | 1.243 (1.112–1.529) · faster |
| Dispatch 1,000 bubbling events | 9.681 | 7.872 | 5.655 | 0.813 (0.628–0.960) · slower | 0.584 (0.509–0.726) · slower |
| Restyle and measure 1,000 rows | 11.357 | 3.632 | 9.968 | 0.320 (0.256–0.382) · slower | 0.878 (0.810–1.043) · unclear |
| Parse and aggregate 10,000 objects | 8.724 | 16.062 | 5.009 | 1.841 (1.383–2.042) · faster | 0.574 (0.384–0.775) · slower |
| Build, filter and sort 10,000 records | 31.293 | 29.328 | 5.848 | 0.937 (0.874–0.993) · slower | 0.187 (0.159–0.236) · slower |
| Repaint and capture 300 tiles | 16.921 | 7.979 | 42.774 | 0.472 (0.415–0.595) · slower | 2.528 (2.239–2.879) · faster |

Against Blood, Crowser was faster on 1 of 9 operations, slower on 8 and inconclusive on 0.

Against Chrome, Crowser was faster on 2 of 9 operations, slower on 5 and inconclusive on 2.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These measurements describe the specified local operations.

## Change since 0.3.0

Separate trials on the same host. The ratio is the original release time divided by the new time. These rows are descriptive and are not paired across runs.

| Operation | 0.3.0 ms | 0.3.1-dev.2 ms | Ratio |
| --- | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 35.813 | 29.337 | 1.221 |
| Parse and lay out a 1,000-row template | 28.197 | 16.915 | 1.667 |
| Update 100 of 1,000 live rows | 11.861 | 11.238 | 1.055 |
| Select and read 500 matching rows | 3.290 | 1.922 | 1.712 |
| Dispatch 1,000 bubbling events | 18.621 | 9.681 | 1.923 |
| Restyle and measure 1,000 rows | 23.120 | 11.357 | 2.036 |
| Parse and aggregate 10,000 objects | 47.128 | 8.724 | 5.402 |
| Build, filter and sort 10,000 records | 55.778 | 31.293 | 1.782 |
| Repaint and capture 300 tiles | 18.274 | 16.921 | 1.080 |

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 92/92 | None |
| [Blood](../0.3.0/blood-apps.json) | 91/92 | scene |
| [Chrome](../0.3.0/chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 8,537 of 9,015 executed variants, with 394 skipped. Against 0.3.0, 2 variants gained a pass and 0 lost one. The [script-mode results](test262.json.gz) cover only these selected directories.

## Executable identities

- crowser · Crowser/0.3.1-dev.2 · SHA-256 `aff167d6e14fde3415a14317f452f4718b461f31214c91831083f419fc99936f`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
