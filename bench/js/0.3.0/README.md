# Crowser 0.3.0 · JavaScript rendering

Linux x64 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz, with 24 measured rounds per operation. The three browsers ran each input in balanced order. Lower median elapsed times are better.

| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |
| --- | ---: | ---: | ---: | --- | --- |
| Create and lay out 1,000 rows | 35.813 | 10.543 | 17.023 | 0.294 (0.228–0.322) · slower | 0.475 (0.377–0.613) · slower |
| Parse and lay out a 1,000-row template | 28.197 | 7.408 | 15.974 | 0.263 (0.233–0.312) · slower | 0.567 (0.509–0.624) · slower |
| Update 100 of 1,000 live rows | 11.861 | 3.451 | 4.920 | 0.291 (0.272–0.342) · slower | 0.415 (0.393–0.481) · slower |
| Select and read 500 matching rows | 3.290 | 1.948 | 2.966 | 0.592 (0.472–0.704) · slower | 0.901 (0.683–1.031) · unclear |
| Dispatch 1,000 bubbling events | 18.621 | 9.191 | 6.568 | 0.494 (0.422–0.540) · slower | 0.353 (0.304–0.385) · slower |
| Restyle and measure 1,000 rows | 23.120 | 3.655 | 11.666 | 0.158 (0.147–0.189) · slower | 0.505 (0.456–0.551) · slower |
| Parse and aggregate 10,000 objects | 47.128 | 20.940 | 5.458 | 0.444 (0.406–0.475) · slower | 0.116 (0.105–0.126) · slower |
| Build, filter and sort 10,000 records | 55.778 | 23.290 | 5.675 | 0.418 (0.377–0.479) · slower | 0.102 (0.089–0.117) · slower |
| Repaint and capture 300 tiles | 18.274 | 9.223 | 44.003 | 0.505 (0.424–0.590) · slower | 2.408 (2.178–2.834) · faster |

Against Blood, Crowser was faster on 0 of 9 operations, slower on 9 and inconclusive on 0.

Against Chrome, Crowser was faster on 1 of 9 operations, slower on 7 and inconclusive on 1.

The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. The verdict requires the entire interval to fall on one side of one. Browser order, raw samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) for the output checks. These are local microbenchmarks, not a website ranking.

## Application checks

| Product | Passed | Missed cases |
| --- | ---: | --- |
| [Crowser](crowser-apps.json) | 90/92 | apps/angular/latest, apps/angular/older |
| [Blood](blood-apps.json) | 91/92 | scene |
| [Chrome](chrome-apps.json) | 91/92 | scene |

The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context can miss that expectation. This is not evidence that the fallback provides better graphics support.

## Selected Test262 script variants

Passed 8,535 of 9,015 executed variants, with 394 skipped. Compared with 0.3.0, 0 gained a pass and 0 lost one. The [script-mode results](test262.json.gz) are a regression check, not a full Test262 score.

## Executable identities

- crowser · Crowser/0.3.0 · SHA-256 `7698f2bdc5a1dc4bc25fc4a705500a97056f4a8a1519933498e09aa50aa36b9f`
- blood · Chrome/151.0.0.0 · SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- chrome · HeadlessChrome/151.0.7922.108 · SHA-256 `7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010`

Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 of Blood Browser 0.1.1 before comparing results.
