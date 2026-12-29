# Browser client compatibility

## 0.3.1-dev.16

[Native 71e26cd](https://github.com/adybag14-cyber/Crowser/commit/71e26cdd3c886f165eb8789c1d81e5cd51a29514) retained all [360 controller outcomes](0.3.1-dev.16-protocol.json) from 0.3.0. Crowser passed 356 by default and 359 with local files enabled. Blood passed 345, and Chrome passed 359. Crowser still reports its own browser name.

The [48 direct pairs with 0.3.0](../js/0.3.1-dev.16/PAIRED-0.3.0.md) favored dev.16 on all nine interactions. Restyling 1,000 rows fell from 18.094 to 3.781 ms. [Against dev.14](../js/0.3.1-dev.16/PAIRED-INTERACTIONS.md), creating and measuring 1,000 rows improved from 16.921 to 15.429 ms. The other eight comparisons and [all framework pairs](../js/0.3.1-dev.16/PAIRED.md) were inconclusive.

The [three-browser trials](../js/0.3.1-dev.16/REPEAT.md) both favored Crowser over Blood on the JSON and record tasks. Only the repeat favored Crowser on queries. Chrome trailed on five of nine interactions both times. Both controls led all [20 keyed framework operations](../js/0.3.1-dev.16/FRAMEWORKS.md). The [CPU samples](../js/0.3.1-dev.16/CPU.md) and [round-trip comparison](../js/0.3.1-dev.16/ROUND-TRIPS.md) track different contributors to these times.

## 0.3.1-dev.14

[Native cbda005](https://github.com/adybag14-cyber/Crowser/commit/cbda00563422ff6a59c33a42c85fd94b977975b6) kept every [controller outcome](0.3.1-dev.14-protocol.json) from 0.3.0. It passed 356/360 by default and 359 with local files enabled. Blood passed 345 and Chrome passed 359. Crowser still reports its own product identity.

The [direct 12-pair comparison](../js/0.3.1-dev.14/PAIRED.md) with dev.13 found one improvement in React load time, from 418.43 to 398.33 ms. The lower end of the ratio interval was 1.001. The other 19 comparisons and all [nine 48-pair interactions](../js/0.3.1-dev.14/PAIRED-INTERACTIONS.md) were inconclusive. Both controls still led all 20 [framework measurements](../js/0.3.1-dev.14/FRAMEWORKS.md).

## 0.3.1-dev.13

[Native cbc8121](https://github.com/adybag14-cyber/Crowser/commit/cbc81213e4fef841010e6808f54c09bc3d52db25) preserved [every controller outcome](0.3.1-dev.13-protocol.json). It passed 356/360 by default and 359 with explicit local file access, compared with 345 for Blood and 359 for Chrome. The remaining assertion checks the browser identity.

[Creating and laying out 1,000 rows](../js/0.3.1-dev.13/PAIRED-INTERACTIONS.md) improved from 16.69 to 15.25 ms over 48 pairs with dev.12. In [paired framework measurements](../js/0.3.1-dev.13/PAIRED.md), Svelte filtering was slower at 29.88 ms against 25.33 ms. The other 19 pairs were inconclusive. The [round-trip study](../js/0.3.1-dev.13/ROUND-TRIPS.md) shows how batching the same script operations affected measured times.

## 0.3.1-dev.12

[Native d879a36](https://github.com/adybag14-cyber/Crowser/commit/d879a36eb24ea3b34825eb978fd04fa55f58dac6) preserved all [360 controller outcomes](0.3.1-dev.12-protocol.json) from 0.3.0. Default settings passed 356. Explicit file access passed 359. Blood passed 345 and Chrome passed 359. The remaining assertion with file access checks browser identity.

The [nine direct comparisons](../js/0.3.1-dev.12/PAIRED-INTERACTIONS.md) and [20 paired framework comparisons](../js/0.3.1-dev.12/PAIRED.md) against dev.11 were inconclusive. [WeakRef changes](../js/0.3.1-dev.12/TEST262.md) account for four additional language passes.

## 0.3.1-dev.11

[Native 2136b4e](https://github.com/adybag14-cyber/Crowser/commit/2136b4e385aead52367ea9f5b9074a4951a675da) matched the [0.3.0 controller results](0.3.1-dev.11-protocol.json) on all 360 IDs, with 356 passes by default and 359 with local files enabled. Blood passed 345 and Chrome passed 359. The outstanding Puppeteer assertion with file access checks the browser identity.

[Direct timing comparisons](../js/0.3.1-dev.11/PAIRED-INTERACTIONS.md) found faster row creation and template parsing than dev.10. [Svelte update, move and filter](../js/0.3.1-dev.11/PAIRED.md) also improved. The [three-browser comparison](../js/0.3.1-dev.11/FRAMEWORKS.md) continues to favor Blood and Chrome on every framework operation.

## 0.3.1-dev.10

[Native 7eb24d7](https://github.com/adybag14-cyber/Crowser/commit/7eb24d745fc8ec7e48fc2646123e404a7156a5dd) kept [each of the controller results](0.3.1-dev.10-protocol.json) from 0.3.0. Crowser passed 356/360 with default permissions and 359/360 with explicit file access. Blood passed 345 and Chrome passed 359. The remaining assertion with file access checks the browser version and user agent.

[Sorting and live edits](../js/0.3.1-dev.10/PAIRED-INTERACTIONS.md) were faster than dev.9. A [separate comparison with dev.8](../js/0.3.1-dev.10/PAIRED-0.3.1-dev.8.md) found no statistically clear changes. [React filtering, Vue updates and Vue moves](../js/0.3.1-dev.10/PAIRED.md) improved from dev.9. All 20 framework timings still favored both reference browsers.

## 0.3.1-dev.9

[Native 41641b3](https://github.com/adybag14-cyber/Crowser/commit/41641b3998806442c169d7b0473eac53f2009fa5) retained [all controller outcomes](0.3.1-dev.9-protocol.json) against 0.3.0. Crowser passed 356 of 360 with the default policy and 359 with explicit file access. Blood and Chrome passed 345 and 359.

[Paired framework measurements](../js/0.3.1-dev.9/PAIRED.md) showed faster Preact moves and Svelte restores than dev.8. Both other browsers still led all 20 framework operations. The [10,000-record interaction](../js/0.3.1-dev.9/PAIRED-INTERACTIONS.md) slowed from 19.62 ms to 36.47 ms. The numeric sorter’s callback decoder did not accept the new paired argument operation. This run predates the fix at 7eb24d7.

## 0.3.1-dev.8

[Native eac4a84](https://github.com/adybag14-cyber/Crowser/commit/eac4a84277f2e574839f36035bb766eeb467ba44) retained [every controller result](0.3.1-dev.8-protocol.json) from 0.3.0. Crowser passed 356 of 360 with default permissions and 359 with local file access explicitly enabled. Blood passed 345 and Chrome passed 359. Puppeteer’s browser identity assertion is the remaining miss with file access.

The [paired framework trials](../js/0.3.1-dev.8/PAIRED.md) show a slower Vue update. All nine [interaction comparisons with dev.7](../js/0.3.1-dev.8/PAIRED-INTERACTIONS.md) were inconclusive. The [replacement study](../js/0.3.1-dev.8/REPLACEMENT.md) includes all 48 samples per method.

## 0.3.1-dev.7

[Native 5672dbe](https://github.com/adybag14-cyber/Crowser/commit/5672dbead84634157fccd5dd0947775f4a1d3683) passed 356 of 360 with default local file restrictions and 359 with explicit local file access. All [case outcomes](0.3.1-dev.7-protocol.json) held steady against 0.3.0. Blood passed 345 and Chrome passed 359. Crowser still identifies itself in the one Puppeteer assertion missed with explicit file access.

[Direct interaction results](../js/0.3.1-dev.7/PAIRED-INTERACTIONS.md) include all 48 pairs. The [keyed application results](../js/0.3.1-dev.7/PAIRED.md) show a slower Vue move and 19 inconclusive comparisons against dev.6.

## 0.3.1-dev.6

In the [native 5eea85c run](https://github.com/adybag14-cyber/Crowser/commit/5eea85c3cc94599792392c09ea58fcc398dc42a1), Crowser passed 356 of 360 checks with default access. Opting into local files in an isolated group raised it to 359. Both policies matched [the original 0.3.0 result per case](0.3.1-dev.6-protocol.json). Blood and Chrome passed 345 and 359 respectively in the pinned control runs. The file-enabled run retains Crowser’s product identity, which differs from the Puppeteer assertion.

The [interaction pairs](../js/0.3.1-dev.6/PAIRED-INTERACTIONS.md) and [keyed application pairs](../js/0.3.1-dev.6/PAIRED.md) compare dev.6 with dev.5. The [48-replacement study](../js/0.3.1-dev.6/REPLACEMENT.md) tracks the memory of one browser process.

## 0.3.1-dev.5

The [5620e95 native binary](https://github.com/adybag14-cyber/Crowser/commit/5620e95ec7f6efee9e9e1ae2c1f0125f2ef69679) retained the [same result on every controller check](0.3.1-dev.5-protocol.json) as 0.3.0. It passed 356 of 360 with default access and 359 with local files enabled in a separate run. Its product identification remains distinct from Chrome. The reference runs passed 345 in Blood and 359 in Chrome.

[Keyed applications](../js/0.3.1-dev.5/FRAMEWORKS.md) and [heavy interactions](../js/0.3.1-dev.5/README.md) used separate timing rounds.

## 0.3.1-dev.4

The [7b3512d binary](https://github.com/adybag14-cyber/Crowser/commit/7b3512d336907117d5782e874ed3ace5a041c0dd) reproduced [all 360 dev.3 controller outcomes](0.3.1-dev.4-protocol.json) under both file policies. Default access passed 356. Enabling local files separately raised this to 359. The remaining Puppeteer assertion requires Chrome identification. Crowser uses its own product name. The pinned Blood and Chrome controls passed 345 and 359 respectively. One protocol test passes only in Crowser among the two 359 totals.

The [interaction](../js/0.3.1-dev.4/README.md) and [framework](../js/0.3.1-dev.4/FRAMEWORKS.md) timings use the same native binary and explicit output checks.

## 0.3.1-dev.3

The [native build at f6e25d5](https://github.com/adybag14-cyber/Crowser/commit/f6e25d58f27e095a257d00ab0ff3a45a90ebaea3) matched 0.3.0 on [every controller case](0.3.1-dev.3-protocol.json) with both access policies. Crowser passed 356 of 360 with default access and 359 with local files enabled in a separate isolated run. The remaining identity assertion checks for a Chrome product string. The original reference runs passed 345 in Blood and 359 in Chrome. The 359 passes in Crowser and Chrome cover different test IDs.

The timed tests use this same Crowser executable. [Keyed applications](../js/0.3.1-dev.3/FRAMEWORKS.md) and [individual heavy interactions](../js/0.3.1-dev.3/README.md) have separate workloads and checks.

## 0.3.0

The [release source](https://github.com/adybag14-cyber/Crowser/tree/4865f40ccf38f4ac743affdcefbc20fcd239fff4) gained **51 cases** over dev.135 with the default policy and lost none. The [360 paired outcomes](0.3.0-protocol.json) retain repeated names by occurrence. Blood and Chrome were both rerun using the same pinned upstream cases. Crowser, built with native CPU settings on Linux x64, used the same executable as [WPT](../wpt/0.3.0/README.md).

| Client | Cases | Dev.135 | Crowser | With local files | Blood | Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 126 | 162 | 163 | 156 | 163 |
| Puppeteer | 157 | 139 | 154 | 156 | 157 | 157 |
| Direct CDP | 40 | 40 | 40 | 40 | 32 | 39 |
| Total | 360 | 305 | 356 | 359 | 345 | 359 |

With default settings Crowser and Blood both passed 341 cases. File URLs, the file chooser and uploadFile require `--allow-local-files` in this test setup. Leave that option off for ordinary untrusted web content. The opt-in run still failed the Puppeteer version and user-agent assertion because Crowser identifies itself. The Chrome run missed a direct CDP case for child counts on collapsed DOM parents. Equal totals therefore cover different cases.

The [shipped Linux musl x64 package](0.3.0-musl-protocol.json) independently produced the same outcomes on all 360 cases with each access policy. Its [WPT file results](../wpt/0.3.0/MUSL.md) differ slightly from the native build.

The [client setup](../../TESTING.md) and [matrix driver](../../tests/cdp_matrix.py) describe the test environment. The [300-round latency study](0.3.0-cdp-latency.md) measures response times separately from this compatibility inventory.

## Dev.135

The [native build at 6942aa0](https://github.com/adybag14-cyber/Crowser/commit/6942aa028377f062368e60b0ce3ef07164153718) passed **305 of 360** upstream automation cases. Blood 0.1.1 passed **345**. Every case name and Blood result matches the previous report. The upstream scripts matched the pinned checkout byte for byte.

| Client | Cases | Dev.133 | Dev.135 | Blood | Both dev.135 and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 127 | 126 | 156 | 122 |
| Puppeteer | 157 | 139 | 139 | 157 | 139 |
| Direct CDP | 40 | 40 | 40 | 32 | 32 |
| Total | 360 | 306 | 305 | 345 | 293 |

Only one case changed from dev.133. Playwright device emulation failed in the full run. It passed three consecutive focused reruns with the same native binary. These retries do not change the 360-case result. The [per-case inventory](0.3.0-dev.135-protocol.json) includes failures and client deadlines.

The executable SHA-256 is `b0c99a0198a9afaeeabef4c536e7f4ae5f0787f674eb05302bb625b60bc4ad8f`. This matches the [complete dev.135 WPT run](../wpt/0.3.0-dev.135/README.md).

## Dev.133

The [native build at 6a9031c](https://github.com/adybag14-cyber/Crowser/commit/6a9031c665643c378cfff9d2bda211fd287bdaa8) passed **306 of 360** upstream automation cases. Blood 0.1.1 passed **345**. Every case name and Blood result matches the previous report. The upstream scripts matched the pinned checkout byte for byte.

| Client | Cases | Dev.116 | Dev.133 | Blood | Both dev.133 and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 105 | 127 | 156 | 123 |
| Puppeteer | 157 | 121 | 139 | 157 | 139 |
| Direct CDP | 40 | 40 | 40 | 32 | 32 |
| Total | 360 | 266 | 306 | 345 | 294 |

Relative to dev.116, 40 cases started passing and 0 stopped passing. New passes include selector and request waits, redirects, HTTP events, response bodies, offline mode, WebSocket frames, console arguments, binding callbacks, cookie isolation, virtual permissions and device settings. The two upstream clients still miss cases involving child frames, popups, uploads and navigation timeouts. The [per-case inventory](0.3.0-dev.133-protocol.json) includes failures and client deadlines.

The executable SHA-256 is `67f5b4f0d6bc45d25a3b0507b7a0145469d5da2880d9ddec3dbae85f51239095`. This matches the [complete dev.133 WPT run](../wpt/0.3.0-dev.133/README.md).

## Dev.116

The [native build at a4e483a](https://github.com/adybag14-cyber/Crowser/commit/a4e483af2fa46c23bf52056adf5a6089447031e4) passed **266 of 360** upstream automation cases. Blood 0.1.1 passed **345**. Every case name and Blood result matches the previous report. The upstream scripts matched the pinned checkout byte for byte.

| Client | Cases | Dev.112 | Dev.116 | Blood | Both dev.116 and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 105 | 105 | 156 | 101 |
| Puppeteer | 157 | 122 | 121 | 157 | 121 |
| Direct CDP | 40 | 40 | 40 | 32 | 32 |
| Total | 360 | 267 | 266 | 345 | 254 |

Relative to dev.112, 0 cases started passing and 1 stopped passing. The changed Puppeteer case checks the error name for waitForSelector. In three isolated reruns on each version both returned Error where the client expected TimeoutError. The table retains the full-run outcomes. The [per-case inventory](0.3.0-dev.116-protocol.json) includes failures and client deadlines.

The executable SHA-256 is `78b4128edb62db37d51a000ee712e43ed96a4cb870fcc02f0ac61be6209e8aab`. This matches the [complete dev.116 WPT run](../wpt/0.3.0-dev.116/README.md).

## Dev.112

The [native build at 466a5c8](https://github.com/adybag14-cyber/Crowser/commit/466a5c87b7b92b27f5c90d317d6f76623166106c) passed **267 of 360** upstream automation cases. Blood 0.1.1 passed **345**. Every case name and Blood result matches the previous report. The upstream scripts matched the pinned checkout byte for byte.

| Client | Cases | Dev.98 | Dev.112 | Blood | Both dev.112 and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 101 | 105 | 156 | 101 |
| Puppeteer | 157 | 117 | 122 | 157 | 122 |
| Direct CDP | 40 | 40 | 40 | 32 | 32 |
| Total | 360 | 258 | 267 | 345 | 255 |

Relative to dev.98, 9 cases started passing and 0 stopped passing. The new passes cover iframe computed styles, hover in both clients, filling a field, keyboard editing, replacing selected text, Unicode input and a selector deadline. Other development and compatibility jobs ran concurrently, which can affect timing. The [per-case inventory](0.3.0-dev.112-protocol.json) includes failures and client deadlines.

The executable SHA-256 is `0c77c6f2c72044317910a6b1366af7a545ca90372630a1104196e062a1fe2f3a`. This matches the [complete dev.112 WPT run](../wpt/0.3.0-dev.112/README.md).

## Dev.98

The [native preview source](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48) passed **258 of 360** cases. Blood 0.1.1 passed **345**. The comparison uses the same 360 test names, including repeated names in occurrence order, and the same Blood results. The upstream case files and runner matched the [pinned checkout](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418/tests/cdp) byte for byte.

| Client | Cases | Dev.4 | Dev.98 | Blood | Both dev.98 and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 90 | 101 | 156 | 97 |
| Puppeteer | 157 | 114 | 117 | 157 | 117 |
| Direct CDP | 40 | 40 | 40 | 32 | 32 |
| Total | 360 | 244 | 258 | 345 | 246 |

Dev.98 gained 15 cases and lost the Playwright fill case relative to dev.4. Gains included frame DOM methods, dialogs, stylesheet injection, selection and masked screenshots. The [individual outcomes](0.3.0-dev.98-protocol.json) include every failure. Client tests ran during other development activity, which can affect deadlines. They are separate from WPT.

The executable SHA-256 is `d71710e9d02f3c9df48a098728710fd178231c791a65bd8fe438721f29b9f5b2`. This matches the [complete dev.98 WPT run](../wpt/0.3.0-dev.98/README.md).

## Dev.4

The native [controller build at db9b616](https://github.com/adybag14-cyber/Crowser/tree/db9b6169340fa108fa14561943d6336c59ca6310) passed **244 of 360** upstream cases on Linux x64. It recovered 22 cases without losing an earlier pass. The original Blood Browser 0.1.1 passed 345. Protocol coverage alone does not predict the outcome of a full client suite.

| Client | Cases | Crowser 0.3.0-dev.2 | Crowser 0.3.0-dev.4 | Blood 0.1.1 | Both newer Crowser and Blood |
| --- | ---: | ---: | ---: | ---: | ---: |
| Playwright | 163 | 89 | 90 | 156 | 86 |
| Puppeteer | 157 | 108 | 114 | 157 | 114 |
| Direct CDP | 40 | 25 | 40 | 32 | 32 |
| Total | 360 | 222 | 244 | 345 | 232 |

The 40 direct protocol cases now include the formerly failing target lifecycle, context disposal, deadline, input, exception, descriptor, DOM update and pipelining scenarios. Playwright gained double click. Puppeteer gained double click, long strings, thrown strings, exception names, unusual number serialization and modified keystrokes.

The full run still missed 73 Playwright and 43 Puppeteer cases. One Playwright history case hit the client memory limit even when run alone. It is recorded as a failure. Cross-origin frames, navigation and network events remain areas of incomplete coverage.

## Method

The [driver](../../tests/cdp_matrix.py) runs the original [upstream tests](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418/tests/cdp) with four requested jobs and an eight-second case timeout. Groups that exceed client limits are retried in smaller parts. The [comparison](../protocols.py) pairs each library and test name in occurrence order. All Blood outcomes use the existing control on this host. The Crowser runs use separate native release builds. Portable archives are different binaries.

- [Earlier results](0.3.0-dev.2-protocol.json) use SHA-256 `00d575eb6bcb759d090c9725bea3fa215e67baad3f5decb8b3905e0099edce2f`.
- [Controller results](0.3.0-dev.4-protocol.json) use SHA-256 `b1616a18a65edc73ddc38482fec4c1083258db41733ed6faf8f7b9b211863309`.

The direct [WebSocket test](../../tests/cdp_remote.mjs) also checks that reading an accessor descriptor leaves the getter untouched, a closed page disappears from discovery, and command order survives a burst of requests. See [test setup](../../TESTING.md) and [engine limits](../../ENGINE.md).
